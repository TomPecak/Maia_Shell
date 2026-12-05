#!/usr/bin/env python3
"""End-to-end test of the plugin in a real (headless) Wayfire.

usage: tests/integration/run.py [--keep]   ($PWM_BUILD: the build directory, default ./build)

Starts Wayfire with the headless backend and the plugin from ./build, opens foot windows and
checks with the test client (build/tests/pwm-probe) what a task manager sees and can do: the
window list and its properties, every state change and action in both directions, access
control, older protocol versions, clients coming and going, and that dragging a window sends
nothing. Wayfire's own IPC (ipc-rules, stipc) is the reference for what really happened.

Needs: wayfire 0.10 (with the ipc, ipc-rules, stipc, move, resize, wm-actions plugins), foot.
"""
import argparse, json, os, queue, shutil, socket, struct, subprocess, sys, tempfile, threading, time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BUILD = os.environ.get('PWM_BUILD') or os.path.join(ROOT, 'build')
PROBE = os.path.join(BUILD, 'tests', 'pwm-probe')

# org_kde_plasma_window_management.state
ACTIVE, MINIMIZED, MAXIMIZED, FULLSCREEN = 0x1, 0x2, 0x4, 0x8
KEEP_ABOVE, KEEP_BELOW, ON_ALL_DESKTOPS, DEMANDS_ATTENTION = 0x10, 0x20, 0x40, 0x80
CLOSEABLE, MINIMIZABLE, MAXIMIZABLE, FULLSCREENABLE = 0x100, 0x200, 0x400, 0x800
MOVABLE, RESIZABLE = 0x8000, 0x10000


class Wayfire:
    def __init__(self, workdir):
        self.dir = workdir
        os.makedirs(os.path.join(workdir, 'config'), exist_ok=True)
        ini = os.path.join(workdir, 'wayfire.ini')
        with open(ini, 'w') as f:
            f.write('''[core]
plugins = ipc ipc-rules stipc move resize wm-actions plasma-window-management
xwayland = false
vwidth = 2
vheight = 1
[output:HEADLESS-1]
mode = 1200x800@60000
[plasma-window-management]
allowed_clients = pwm-probe
check_permissions = true
''')
        self.sock = os.path.join(os.environ.get('XDG_RUNTIME_DIR', '/tmp'), f'pwm-it-{os.getpid()}.sock')
        env = dict(os.environ)
        for var in ('WAYLAND_DISPLAY', 'DISPLAY', 'WAYLAND_SOCKET'):
            env.pop(var, None)
        env.update({
            'WLR_BACKENDS': 'headless', 'WLR_HEADLESS_OUTPUTS': '1', 'WLR_LIBINPUT_NO_DEVICES': '1',
            'WAYFIRE_PLUGIN_PATH': BUILD, 'WAYFIRE_PLUGIN_XML_PATH': os.path.join(ROOT, 'metadata'),
            '_WAYFIRE_SOCKET': self.sock, 'XDG_CONFIG_HOME': os.path.join(workdir, 'config'),
        })
        self.env = env
        self.log_path = os.path.join(workdir, 'wayfire.log')
        self.log = open(self.log_path, 'w')
        self.proc = subprocess.Popen(['wayfire', '-c', ini], env=env, stdout=self.log, stderr=subprocess.STDOUT)
        for _ in range(100):
            if os.path.exists(self.sock):
                break
            time.sleep(0.1)
        time.sleep(0.5)
        self.s = socket.socket(socket.AF_UNIX)
        self.s.connect(self.sock)
        self.display = self.call('stipc/get_display')['wayland']
        self.client_env = dict(env, WAYLAND_DISPLAY=self.display)

    def call(self, method, data=None):
        msg = json.dumps({'method': method, 'data': data or {}}).encode()
        self.s.sendall(struct.pack('<I', len(msg)) + msg)
        size = struct.unpack('<I', self._recv(4))[0]
        return json.loads(self._recv(size))

    def _recv(self, n):
        data = b''
        while len(data) < n:
            chunk = self.s.recv(n - len(data))
            if not chunk:
                raise EOFError('wayfire closed the IPC connection (crashed?)')
            data += chunk
        return data

    def views(self):
        return [v for v in self.call('window-rules/list-views') if v.get('type') == 'toplevel' and v.get('mapped')]

    def view(self, vid):
        return next((v for v in self.views() if v['id'] == vid), None)

    def open_window(self, app_id, title, command=''):
        before = {v['id'] for v in self.views()}
        self.call('stipc/run', {'cmd': f"foot --app-id={app_id} --title='{title}' --window-size-pixels=400x250 {command}"})
        for _ in range(100):
            new = [v for v in self.views() if v['id'] not in before]
            if new:
                time.sleep(0.5)
                return new[0]['id']
            time.sleep(0.1)
        raise RuntimeError('window did not appear')

    def move_cursor(self, x, y):
        self.call('stipc/move_cursor', {'x': x, 'y': y})

    def click(self):
        self.call('stipc/feed_button', {'combo': 'BTN_LEFT', 'mode': 'full'})

    def log_text(self):
        if not self.log.closed:
            self.log.flush()
        with open(self.log_path, errors='replace') as f:
            return f.read()

    def close(self):
        self.proc.terminate()
        try:
            self.proc.wait(5)
        except subprocess.TimeoutExpired:
            self.proc.kill()
        self.log.close()


class Probe:
    """pwm-probe as a subprocess: commands on stdin, JSON events on stdout"""

    def __init__(self, wf, executable=PROBE, version=None):
        args = [executable] + (['--version', str(version)] if version else [])
        self.proc = subprocess.Popen(args, env=wf.client_env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     text=True, bufsize=1)
        self.events = queue.Queue()
        self.all = []
        threading.Thread(target=self._read, daemon=True).start()
        self.bound = self.wait('bound')
        self.wait('ready')

    def _read(self):
        for line in self.proc.stdout:
            event = json.loads(line)
            self.all.append(event)
            self.events.put(event)
        self.events.put({'event': 'eof'})

    def send(self, line):
        self.proc.stdin.write(line + '\n')
        self.proc.stdin.flush()

    def wait(self, name, timeout=5, **match):
        deadline = time.time() + timeout
        while time.time() < deadline:
            try:
                event = self.events.get(timeout=max(0.01, deadline - time.time()))
            except queue.Empty:
                break
            if event['event'] == name and all(event.get(k) == v for k, v in match.items()):
                return event
            if event['event'] in ('disconnected', 'eof'):
                raise AssertionError(f'probe ended while waiting for {name}: {event}')
        raise AssertionError(f'no {name} {match} within {timeout}s')

    def sync(self):
        """Every event up to now (the plugin handled everything sent before)"""
        start = len(self.all)
        self.send('sync')
        self.wait('synced')
        return self.all[start:-1]

    def flags(self, uuid):
        states = [e['flags'] for e in self.all if e['event'] == 'state' and e['uuid'] == uuid]
        return states[-1] if states else None

    def window_events(self, uuid):
        return [e for e in self.all if e.get('uuid') == uuid]

    def quit(self):
        try:
            self.send('quit')
            self.proc.wait(3)
        except (BrokenPipeError, subprocess.TimeoutExpired):
            self.proc.kill()


def wait_until(predicate, what, timeout=5):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if predicate():
            return
        time.sleep(0.05)
    raise AssertionError(f'timed out: {what}')


def uuid_of(vid):
    return f'wayfire-{vid}'


results = []


def check(name, condition, detail=''):
    results.append((name, bool(condition)))
    print(('ok    ' if condition else 'FAIL  ') + name + (f'  ({detail})' if detail and not condition else ''))


def set_state(probe, uuid, flags, state):
    probe.send(f'set_state {uuid} {flags} {state}')
    probe.sync()


def has_flag(probe, uuid, flag):
    flags = probe.flags(uuid)
    return flags is not None and bool(flags & flag)


def flag_becomes(probe, uuid, flag, value, timeout=3):
    """Whether the flag reaches `value` (the state of a window changes when its client acknowledged it)"""
    deadline = time.time() + timeout
    while time.time() < deadline:
        probe.sync()
        if has_flag(probe, uuid, flag) == value:
            return True
        time.sleep(0.05)
    return False


def run(wf, workdir):
    # --- Window list ---
    probe = Probe(wf)
    check('binds version 17', probe.bound['version'] == 17 and probe.bound['offered'] == 17, probe.bound)
    events = probe.sync()
    check('show desktop state sent on bind', any(e['event'] == 'show_desktop' and e['state'] == 0 for e in probe.all))
    check('no windows at start', not any(e['event'] == 'window' for e in probe.all))

    a = wf.open_window('pwm-a', 'Alpha', "sh -c 'sleep 2; printf \"\\033]2;Beta\\007\"; exec sleep 600'")
    ua = uuid_of(a)
    probe.wait('initial_state', uuid=ua)
    ev = probe.window_events(ua)
    view_a = wf.view(a)
    check('window announced with its uuid', any(e['event'] == 'window' and e['id'] == a for e in probe.all))
    check('app id', any(e['event'] == 'app_id' and e['app_id'] == 'pwm-a' for e in ev))
    check('title', any(e['event'] == 'title' and e['title'] == 'Alpha' for e in ev))
    check('pid is the client process', any(e['event'] == 'pid' and e['pid'] == view_a['pid'] for e in ev),
          f"{[e for e in ev if e['event'] == 'pid']} vs {view_a['pid']}")
    check('no parent', any(e['event'] == 'parent' and e['parent'] == '' for e in ev))
    check('state before initial_state',
          [e['event'] for e in ev].index('state') < [e['event'] for e in ev].index('initial_state'))
    flags = probe.flags(ua)
    caps = CLOSEABLE | MINIMIZABLE | MAXIMIZABLE | FULLSCREENABLE | MOVABLE | RESIZABLE
    check('capabilities', flags is not None and flags & caps == caps, hex(flags or 0))
    check('active (it has the focus)', has_flag(probe, ua, ACTIVE))
    check('no geometry, icon or virtual desktop events',
          not any(e['event'] in ('geometry', 'client_geometry', 'icon_changed', 'virtual_desktop_entered',
                                 'themed_icon') for e in ev))

    probe.wait('title', uuid=ua, title='Beta', timeout=6)
    check('title change', True)

    b = wf.open_window('pwm-b', 'Bravo')
    ub = uuid_of(b)
    probe.wait('initial_state', uuid=ub)
    probe.sync()
    check('second window active', has_flag(probe, ub, ACTIVE))
    check('first window no longer active', not has_flag(probe, ua, ACTIVE))

    probe.send('stacking')
    order = probe.wait('stacking')['uuids']
    check('stacking order bottom to top', order == [ua, ub], order)

    # --- Actions ---
    set_state(probe, ua, ACTIVE, ACTIVE)
    wait_until(lambda: wf.view(a)['activated'], 'A activated')
    probe.sync()
    check('activate', has_flag(probe, ua, ACTIVE) and not has_flag(probe, ub, ACTIVE))

    set_state(probe, ua, MINIMIZED, MINIMIZED)
    wait_until(lambda: wf.view(a)['minimized'], 'A minimized')
    probe.sync()
    check('minimize', has_flag(probe, ua, MINIMIZED))
    set_state(probe, ua, MINIMIZED, 0)
    wait_until(lambda: not wf.view(a)['minimized'], 'A restored')
    probe.sync()
    check('restore', not has_flag(probe, ua, MINIMIZED))

    set_state(probe, ua, MINIMIZED, MINIMIZED)
    wait_until(lambda: wf.view(a)['minimized'], 'A minimized again')
    set_state(probe, ua, ACTIVE, ACTIVE)
    wait_until(lambda: not wf.view(a)['minimized'] and wf.view(a)['activated'], 'activate restores')
    probe.sync()
    check('activating a minimized window restores it',
          not has_flag(probe, ua, MINIMIZED) and has_flag(probe, ua, ACTIVE))

    set_state(probe, ua, MAXIMIZED, MAXIMIZED)
    wait_until(lambda: wf.view(a)['tiled-edges'] == 15, 'A maximized')
    check('maximize', flag_becomes(probe, ua, MAXIMIZED, True))
    set_state(probe, ua, MAXIMIZED, 0)
    wait_until(lambda: wf.view(a)['tiled-edges'] == 0, 'A unmaximized')
    check('unmaximize', flag_becomes(probe, ua, MAXIMIZED, False))

    set_state(probe, ua, FULLSCREEN, FULLSCREEN)
    wait_until(lambda: wf.view(a)['fullscreen'], 'A fullscreen')
    check('fullscreen', flag_becomes(probe, ua, FULLSCREEN, True))
    set_state(probe, ua, FULLSCREEN, 0)
    wait_until(lambda: not wf.view(a)['fullscreen'], 'A not fullscreen')
    check('leave fullscreen', flag_becomes(probe, ua, FULLSCREEN, False))

    set_state(probe, ua, KEEP_ABOVE, KEEP_ABOVE)
    check('keep above (wm-actions)', has_flag(probe, ua, KEEP_ABOVE))
    set_state(probe, ua, KEEP_ABOVE, 0)
    probe.sync()
    check('keep above off', not has_flag(probe, ua, KEEP_ABOVE))

    set_state(probe, ua, ON_ALL_DESKTOPS, ON_ALL_DESKTOPS)
    wait_until(lambda: wf.view(a)['sticky'], 'A sticky')
    probe.sync()
    check('on all workspaces (sticky)', has_flag(probe, ua, ON_ALL_DESKTOPS))
    set_state(probe, ua, ON_ALL_DESKTOPS, 0)
    wait_until(lambda: not wf.view(a)['sticky'], 'A not sticky')
    probe.sync()
    check('sticky off', not has_flag(probe, ua, ON_ALL_DESKTOPS))

    set_state(probe, ua, KEEP_BELOW | DEMANDS_ATTENTION, KEEP_BELOW | DEMANDS_ATTENTION)
    check('flags Wayfire cannot change are ignored', not has_flag(probe, ua, KEEP_BELOW) and wf.view(a))

    # Interactive move and resize: the window follows the pointer until a click. Wayfire's move
    # plugin grabs the window where the last button press was (here: a click into the window) and
    # moves it on screen only; the new position is set when the button is released.
    g0 = wf.view(a)['geometry']
    cx, cy = g0['x'] + g0['width'] // 2, g0['y'] + g0['height'] // 2
    wf.move_cursor(cx, cy)
    wf.click()
    time.sleep(0.2)
    probe.send(f'move {ua}')
    probe.sync()
    for step in range(1, 6):
        wf.move_cursor(cx + 20 * step, cy + 10 * step)
        time.sleep(0.03)
    wf.click()
    time.sleep(0.3)
    g1 = wf.view(a)['geometry']
    check('request_move: the window follows the pointer until a click',
          (g1['x'] - g0['x'], g1['y'] - g0['y']) == (100, 50), f'{g0} -> {g1}')

    # Resize from the edges nearest to the pointer (here the bottom right corner)
    rx, ry = g1['x'] + g1['width'] - 10, g1['y'] + g1['height'] - 10
    wf.move_cursor(rx, ry)
    probe.send(f'resize {ua}')
    probe.sync()
    for step in range(1, 6):
        wf.move_cursor(rx + 12 * step, ry + 12 * step)
        time.sleep(0.03)
    wf.click()
    time.sleep(0.4)
    g2 = wf.view(a)['geometry']
    check('request_resize: the window grows with the pointer',
          g2['width'] > g1['width'] and g2['height'] > g1['height'] and (g2['x'], g2['y']) == (g1['x'], g1['y']),
          f'{g1} -> {g2}')

    # Lightness: dragging a window sends nothing
    wf.move_cursor(300, 300)
    before = probe.sync()
    probe.send(f'move {ub}')
    probe.sync()
    for step in range(1, 21):
        wf.move_cursor(300 + 5 * step, 300 + 3 * step)
        time.sleep(0.01)
    during = probe.sync()
    wf.click()
    check('no events while a window is dragged', during == [], during)

    probe.send(f'icon {ua}')
    icon = probe.wait('icon', uuid=ua)
    check('get_icon: no icon (descriptor closed)', icon['bytes'] == 0, icon)

    probe.send('unknown')
    probe.wait('unmapped', uuid='unknown-uuid')
    check('unknown uuid: initial_state then unmapped',
          [e['event'] for e in probe.window_events('unknown-uuid')] == ['initial_state', 'unmapped'])

    probe.send('show_desktop')
    probe.sync()
    check('show_desktop is ignored', all(not v['minimized'] for v in wf.views()))

    # --- Older client: version 13 (the oldest maia-windows-service accepts) ---
    old = Probe(wf, version=13)
    old.sync()
    check('version 13 client gets the windows', {e['uuid'] for e in old.all if e['event'] == 'window'} == {ua, ub})
    check('version 13 client gets the stacking order on bind',
          any(e['event'] == 'stacking_order_uuid_changed' for e in old.all))
    old.quit()

    # --- Access control ---
    other = os.path.join(workdir, 'other-client')
    shutil.copy(PROBE, other)
    denied = Probe(wf, executable=other)
    denied.sync()
    check('other program: bound, but no windows', not any(e['event'] == 'window' for e in denied.all))
    check('other program: a warning in the log', 'may not see the windows' in wf.log_text())
    denied.send(f'set_state {ua} {MINIMIZED} {MINIMIZED}')
    denied.sync()
    check('other program: still connected', denied.proc.poll() is None)
    denied.quit()

    wf.call('wayfire/set-config-options', {'plasma-window-management/check_permissions': False})
    open_probe = Probe(wf, executable=other)
    open_probe.sync()
    check('check_permissions off: any program sees the windows',
          {e['uuid'] for e in open_probe.all if e['event'] == 'window'} == {ua, ub})
    open_probe.quit()
    wf.call('wayfire/set-config-options', {'plasma-window-management/check_permissions': True})

    # --- Close ---
    probe.send(f'close {ub}')
    probe.wait('unmapped', uuid=ub)
    wait_until(lambda: wf.view(b) is None, 'B closed')
    check('close: unmapped and gone', True)

    # --- Clients coming and going ---
    probe.proc.kill()
    probe.proc.wait()
    time.sleep(0.3)
    c = wf.open_window('pwm-c', 'Charlie')   # opened with no client: not tracked
    fresh = Probe(wf)
    fresh.sync()
    seen = {e['uuid'] for e in fresh.all if e['event'] == 'window'}
    check('a new client after the last one left sees every window', seen == {ua, uuid_of(c)}, seen)
    fresh.quit()

    check('wayfire still running', wf.proc.poll() is None)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--keep', action='store_true', help='keep the work directory (wayfire.log)')
    args = parser.parse_args()
    if not os.path.exists(os.path.join(BUILD, 'libplasma-window-management.so')) or not os.path.exists(PROBE):
        sys.exit('build first: meson setup build && ninja -C build')

    workdir = tempfile.mkdtemp(prefix='pwm-it-')
    wf = Wayfire(workdir)
    try:
        run(wf, workdir)
    except Exception as error:
        check('test run', False, repr(error))
    finally:
        wf.close()
        crashed = 'Segmentation' in wf.log_text() or 'terminate called' in wf.log_text()
        check('no crash in the log', not crashed)
        if args.keep:
            print('work directory:', workdir)
        else:
            shutil.rmtree(workdir, ignore_errors=True)

    failed = [name for name, ok in results if not ok]
    print(f'{len(results)} checks, {len(failed)} failed')
    sys.exit(1 if failed else 0)


if __name__ == '__main__':
    main()
