#!/usr/bin/env python3
"""Maia's window list on Wayfire: the plugin with the real maia-windows-service and Maia.Windows.

usage: tests/integration/maia.py --service PATH --qml-dir DIR

  --service   the maia-windows-service executable (e.g. <Maia prefix>/libexec/maia-windows-service)
  --qml-dir   the directory with Maia's QML modules (the one holding Maia/Windows)

Headless Wayfire with the plugin, two foot windows, maia-windows-service as the plugin's client
(allowed by name, as in a Maia session) and a QML TasksModel (what Maia's taskbars use) in an
offscreen qml6. The QML side lists the windows and asks for minimize, activate, maximize, keep
above, fullscreen and close one after the other; Wayfire's IPC checks each one happened.

Needs what run.py needs, and qml6.
"""
import argparse, json, os, shutil, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import run as harness  # noqa: E402

QML = r'''
import QtQuick
import Maia.Windows

Item {
    TasksModel { id: tasks }

    Instantiator {
        id: rows
        model: tasks
        delegate: QtObject {
            property string title: model.display
            property bool active: model.IsActive
            property bool minimized: model.IsMinimized
            property bool maximized: model.IsMaximized
            property bool keepAbove: model.IsKeepAbove
            property bool fullScreen: model.IsFullScreen
            property int pid: model.AppPid
        }
    }

    function row(title) {
        for (let i = 0; i < rows.count; ++i)
            if (rows.objectAt(i).title === title)
                return i
        return -1
    }

    function dump(step) {
        let list = []
        for (let i = 0; i < rows.count; ++i) {
            const r = rows.objectAt(i)
            list.push({title: r.title, active: r.active, minimized: r.minimized, maximized: r.maximized,
                       keepAbove: r.keepAbove, fullScreen: r.fullScreen, pid: r.pid})
        }
        console.log("STEP " + step + " " + JSON.stringify({connected: tasks.connected, rows: list}))
    }

    property var steps: [
        function() {},
        function() { tasks.requestToggleMinimized(tasks.makeModelIndex(row("Alpha"))) },
        function() { tasks.requestActivate(tasks.makeModelIndex(row("Alpha"))) },
        function() { tasks.requestToggleMaximized(tasks.makeModelIndex(row("Alpha"))) },
        function() { tasks.requestToggleMaximized(tasks.makeModelIndex(row("Alpha"))) },
        function() { tasks.requestToggleKeepAbove(tasks.makeModelIndex(row("Alpha"))) },
        function() { tasks.requestToggleFullScreen(tasks.makeModelIndex(row("Alpha"))) },
        function() { tasks.requestToggleFullScreen(tasks.makeModelIndex(row("Alpha"))) },
        function() { tasks.requestClose(tasks.makeModelIndex(row("Bravo"))) },
    ]
    property int step: 0

    Timer {
        interval: 1500; repeat: true; running: true
        onTriggered: {
            if (step > 0)
                dump(step - 1)
            if (step >= steps.length) {
                Qt.quit()
                return
            }
            steps[step]()
            step++
        }
    }
}
'''


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--service', required=True)
    parser.add_argument('--qml-dir', required=True)
    parser.add_argument('--keep', action='store_true')
    args = parser.parse_args()

    workdir = tempfile.mkdtemp(prefix='pwm-maia-')
    wf = harness.Wayfire(workdir)
    service = qml = None
    check = harness.check
    try:
        wf.call('wayfire/set-config-options', {'plasma-window-management/allowed_clients': 'maia-windows-service'})
        a = wf.open_window('pwm-a', 'Alpha')
        b = wf.open_window('pwm-b', 'Bravo')

        socket_path = os.path.join(os.environ.get('XDG_RUNTIME_DIR', '/tmp'), f'pwm-maia-{os.getpid()}.sock')
        env = dict(wf.client_env, MAIA_WINDOWS_SOCKET=socket_path, XDG_DATA_HOME=os.path.join(workdir, 'data'),
                   XDG_CONFIG_HOME=os.path.join(workdir, 'config'))
        service = subprocess.Popen([args.service], env=env, stdout=open(os.path.join(workdir, 'service.log'), 'w'),
                                   stderr=subprocess.STDOUT)
        for _ in range(50):
            if os.path.exists(socket_path):
                break
            time.sleep(0.1)
        check('maia-windows-service runs and listens', service.poll() is None and os.path.exists(socket_path))

        qml_file = os.path.join(workdir, 'tasks.qml')
        with open(qml_file, 'w') as f:
            f.write(QML)
        qml_env = dict(env, QT_QPA_PLATFORM='offscreen', QML_IMPORT_PATH=args.qml_dir)
        qml_env.pop('WAYLAND_DISPLAY', None)  # the socket path is explicit; Qt draws offscreen
        qml = subprocess.Popen(['qml6', qml_file], env=qml_env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                               text=True)

        expect = {
            0: lambda s: s['connected'] and {r['title'] for r in s['rows']} == {'Alpha', 'Bravo'},
            1: lambda s: wf.view(a)['minimized'] and row(s, 'Alpha')['minimized'],
            2: lambda s: wf.view(a)['activated'] and not wf.view(a)['minimized'] and row(s, 'Alpha')['active'],
            3: lambda s: wf.view(a)['tiled-edges'] == 15 and row(s, 'Alpha')['maximized'],
            4: lambda s: wf.view(a)['tiled-edges'] == 0 and not row(s, 'Alpha')['maximized'],
            5: lambda s: row(s, 'Alpha')['keepAbove'],
            6: lambda s: wf.view(a)['fullscreen'] and row(s, 'Alpha')['fullScreen'],
            7: lambda s: not wf.view(a)['fullscreen'] and not row(s, 'Alpha')['fullScreen'],
            8: lambda s: wf.view(b) is None and {r['title'] for r in s['rows']} == {'Alpha'},
        }
        names = ['TasksModel lists both windows', 'minimize', 'activate (restores)', 'maximize', 'restore size',
                 'keep above', 'fullscreen', 'leave fullscreen', 'close']
        pid_checked = False
        for line in qml.stdout:
            if 'STEP ' not in line:
                continue
            step, payload = line.split('STEP ', 1)[1].split(' ', 1)
            state = json.loads(payload)
            step = int(step)
            check(f'maia: {names[step]}', expect[step](state), state)
            if step == 0 and not pid_checked:
                pid_checked = True
                check('maia: pid of the window', row(state, 'Alpha')['pid'] == wf.view(a)['pid'], state)
        qml.wait(10)
        check('maia: qml run finished', qml.returncode == 0)
    except Exception as error:
        check('maia test run', False, repr(error))
    finally:
        for proc in (qml, service):
            if proc and proc.poll() is None:
                proc.terminate()
                proc.wait(5)
        wf.close()
        if args.keep:
            print('work directory:', workdir)
        else:
            shutil.rmtree(workdir, ignore_errors=True)

    failed = [name for name, ok in harness.results if not ok]
    print(f'{len(harness.results)} checks, {len(failed)} failed')
    sys.exit(1 if failed else 0)


def row(state, title):
    return next((r for r in state['rows'] if r['title'] == title), {})


if __name__ == '__main__':
    main()
