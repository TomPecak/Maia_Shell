#!/usr/bin/env python3
"""GUI tests of the application menus (Lumen's start menu, Maia's App Library, Ubuntu 24.04's
launcher and dock, XPLuna's start menu) as they really run:
headless Wayfire on the GPU, a D-Bus of their own, a home of their own with fake applications next
to the system's, the apps service, the frontend's file through the build's appMaiaServer, real
input through Wayfire's stipc. They check what the menus show and start (with an activation
token) and how long the frames take (over 28 ms: a frame missed at 60 Hz, which shows as about
33 ms).

    run.py lumen|lumen-pins|lumen-screens|maia|maia-pins|maia-screens|ubuntu|xpluna [--build DIR] [--scenario FILE] [--keep]

Needs wayfire with the ipc, ipc-rules, stipc and xdg-activation plugins, and a build with
appMaiaServer, the QML modules and maia-apps-service. Nothing of a running Maia session is used:
no MAIA_* variable reaches a process, the runtime directory is /run/user/<uid>/mgui; only the
processes started here are stopped. Results: <build>/gui-tests/<frontend>/ (logs, screenshots).
"""
import argparse
import importlib.util
import json
import os
import shutil
import socket
import struct
import subprocess
import sys
import threading
import time

# No __pycache__ next to the scenarios in the source tree
sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "../../../.."))

FRONTENDS = {
    # frontend, the tested file, its scenario
    "lumen": ("Lumen", "lumen_start_menu.qml", "scenario_lumen.py"),
    # The taskbar's pinned applications with real windows (the window service, Maia's Wayfire
    # plugin, foot)
    "lumen-pins": ("Lumen", "lumen_pinned_apps.qml", "scenario_lumen_pins.py"),
    # The kitchen timer's layer: under the windows, its alarm over them
    "lumen-timer": ("Lumen", "lumen_timer.qml", "scenario_lumen_timer.py"),
    "maia": ("Maia", "maia_app_library.qml", "scenario_maia.py"),
    # The dock's pinned applications with real windows
    "maia-pins": ("Maia", "maia_dock_pins.qml", "scenario_maia_pins.py"),
    # The widgets of the desktop: the clock's styles
    "maia-widgets": ("Maia", "maia_widgets.qml", "scenario_maia_widgets.py"),
    # Two screens and the displays service: every window on the primary one, the wallpaper on both
    "lumen-screens": ("Lumen", "lumen_screens.qml", "scenario_screens.py"),
    "maia-screens": ("Maia", "maia_screens.qml", "scenario_screens.py"),
    "ubuntu": ("Ubuntu 24.04", "ubuntu_launcher_dock.qml", "scenario_ubuntu.py"),
    "xpluna": ("XPLuna", "xpluna_start_menu.qml", "scenario_xpluna.py"),
}

# Frontends tested with windows: the window service on Wayfire (plasma-window-management)
WITH_WINDOWS = {"lumen-pins", "maia-pins", "ubuntu"}

# Frontends tested on two screens (HEADLESS-1 1280x800, HEADLESS-2 1920x1080) with the displays
# service on Wayfire (its default layout: the larger one primary at 0,0)
WITH_SCREENS = {"lumen-screens", "maia-screens"}

# The pinned applications a test starts with (the service's file, as a user left it)
PINS = {
    "lumen-pins": {"global": {}, "frontends": {"org.maia.lumen": {
        "taskbar": ["probe-window.desktop", "probe-zebra.desktop"], "startMenu": ["probe-turtle.desktop"]}}},
    "maia-pins": {"global": {}, "frontends": {"org.maia.maia": {"dock": ["probe-window.desktop", "probe-zebra.desktop"]}}},
    "ubuntu": {"global": {}, "frontends": {"org.maia.ubuntu": {"dock": ["probe-window.desktop", "probe-zebra.desktop"]}}},
    # Saved empty: the defaults (Maia Files, Firefox, Maia Settings) are not the test's
    "xpluna": {"global": {}, "frontends": {"org.maia.xpluna": {"startMenu": []}}},
}

# Fake applications: they write how they were started (name, activation token)
FAKE_APPS = [
    ("probe-turtle", "Probe Żółw", "Keywords=sandbox;reptile;\n"),
    ("probe-zebra", "Probe Zebra", "GenericName=Striped Tool\n"),
    ("probe-quoted", "Probe Quoted", ""),
]


class Harness:
    def __init__(self, frontend, build):
        self.frontend = frontend
        self.build = build
        self.work = os.path.join(build, "gui-tests", frontend)
        self.run_dir = f"/run/user/{os.getuid()}/mgui"
        self.commands = os.path.join(self.work, "commands")
        self.procs = []
        self.reports = {}
        self.lines = []
        self.counter = 0
        self.cond = threading.Condition()

    # --- Processes ---

    def start(self, cmd, env, log):
        out = subprocess.PIPE if log is None else open(os.path.join(self.work, log), "w")
        p = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=out)
        self.procs.append(p)
        return p

    def stop_all(self):
        for p in reversed(self.procs):
            if p.poll() is None:
                p.terminate()
        for p in reversed(self.procs):
            try:
                p.wait(3)
            except subprocess.TimeoutExpired:
                p.kill()

    def wait_for(self, path, what):
        for _ in range(100):
            if os.path.exists(path):
                return
            time.sleep(0.1)
        raise RuntimeError(f"{what} did not start")

    def setup(self):
        shutil.rmtree(self.work, ignore_errors=True)
        shutil.rmtree(self.run_dir, ignore_errors=True)
        os.makedirs(self.run_dir, mode=0o700)
        home = os.path.join(self.work, "home")
        apps = os.path.join(home, ".local/share/applications")
        settings = self.work + "/maia-config"
        for d in [apps, home + "/.config", home + "/.cache", self.work + "/bin", settings]:
            os.makedirs(d, exist_ok=True)
        open(self.commands, "w").close()

        probe = os.path.join(self.work, "bin/probe")
        with open(probe, "w") as f:
            f.write(f"#!/bin/sh\necho \"$1 token=$XDG_ACTIVATION_TOKEN\" >> '{self.work}/ran'\n")
        os.chmod(probe, 0o755)
        for id, name, extra in FAKE_APPS:
            with open(os.path.join(apps, id + ".desktop"), "w") as f:
                f.write(f"[Desktop Entry]\nType=Application\nName={name}\nExec={probe} {id.split('-')[1]}\n"
                        f"Icon=utilities-terminal\n{extra}")
        if self.frontend in WITH_WINDOWS:
            # An application with a window: foot, with its own app id (the window service finds
            # its desktop entry by it); it writes that it started, then waits
            # (foot takes the activation token for itself: the wrapper writes it first)
            window_probe = os.path.join(self.work, "bin/probe-window")
            with open(window_probe, "w") as f:
                f.write(f"#!/bin/sh\necho \"window token=$XDG_ACTIVATION_TOKEN\" >> '{self.work}/ran'\n"
                        "exec foot --app-id=probe-window --title=Probe sleep 600\n")
            os.chmod(window_probe, 0o755)
            with open(os.path.join(apps, "probe-window.desktop"), "w") as f:
                f.write(f"[Desktop Entry]\nType=Application\nName=Probe Window\nIcon=utilities-terminal\nExec={window_probe}\n")
        if self.frontend in PINS:
            # The apps service's own settings file
            with open(os.path.join(settings, "maia-apps-service.json"), "w") as f:
                json.dump({"favorites": [], "pins": PINS[self.frontend]}, f)

        # A clean environment: nothing of the session that runs the test
        env = {
            "PATH": "/usr/bin:/bin", "HOME": home, "XDG_RUNTIME_DIR": self.run_dir,
            "XDG_CONFIG_HOME": home + "/.config", "XDG_DATA_HOME": home + "/.local/share",
            "XDG_CACHE_HOME": home + "/.cache", "XDG_DATA_DIRS": "/usr/share", "XDG_CURRENT_DESKTOP": "KDE",
            "LANG": "pl_PL.UTF-8", "QT_NO_XDG_DESKTOP_PORTAL": "1", "DBUS_SYSTEM_BUS_ADDRESS": "unix:path=/nonexistent",
            # The settings of this Maia version (the session sets it): the service's favourites
            "MAIA_CONFIG_DIR": settings,
        }
        bus = os.path.join(self.run_dir, "bus")
        self.start(["dbus-daemon", "--session", "--address=unix:path=" + bus, "--nofork", "--nopidfile"], env, "dbus.log")
        self.wait_for(bus, "dbus-daemon")
        env["DBUS_SESSION_BUS_ADDRESS"] = "unix:path=" + bus

        ini = os.path.join(self.work, "wayfire.ini")
        windows = self.frontend in WITH_WINDOWS
        with open(ini, "w") as f:
            plugins = "ipc ipc-rules stipc xdg-activation" + (" plasma-window-management" if windows else "")
            f.write(f"[core]\nplugins = {plugins}\n\n[output:HEADLESS-1]\nmode = 1280x800@60000\n")
            if self.frontend in WITH_SCREENS:
                f.write("\n[output:HEADLESS-2]\nmode = 1920x1080@60000\n")
            if windows:
                f.write("\n[plasma-window-management]\nallowed_clients = maia-windows-service\n")
        self.ipc_socket = os.path.join(self.run_dir, "wf.sock")
        outputs = "2" if self.frontend in WITH_SCREENS else "1"
        wenv = dict(env, WLR_BACKENDS="headless", WLR_HEADLESS_OUTPUTS=outputs, WLR_LIBINPUT_NO_DEVICES="1",
                    WLR_RENDER_DRM_DEVICE="/dev/dri/renderD128", _WAYFIRE_SOCKET=self.ipc_socket)
        if windows:
            # Maia's plugin from the build, as the session loads it from the prefix
            wenv["WAYFIRE_PLUGIN_PATH"] = os.path.join(self.build, "Maia/compositors/wayfire/plasma-window-management")
            wenv["WAYFIRE_PLUGIN_XML_PATH"] = os.path.join(ROOT, "Maia/compositors/wayfire/plasma-window-management/metadata")
        self.start(["wayfire", "-c", ini], wenv, "wayfire.log")
        self.wait_for(self.ipc_socket, "Wayfire")
        displays = [n for n in os.listdir(self.run_dir) if n.startswith("wayland-") and not n.endswith(".lock")]
        env["WAYLAND_DISPLAY"] = displays[0]

        env["MAIA_APPS_SOCKET"] = os.path.join(self.run_dir, "apps.sock")
        self.start([os.path.join(self.build, "cargo/debug/maia-apps-service")], env, "apps.log")
        self.wait_for(env["MAIA_APPS_SOCKET"], "maia-apps-service")
        if windows:
            env["MAIA_WINDOWS_SOCKET"] = os.path.join(self.run_dir, "windows.sock")
            self.start([os.path.join(self.build, "cargo/debug/maia-windows-service")], env, "windows.log")
            self.wait_for(env["MAIA_WINDOWS_SOCKET"], "maia-windows-service")
        if self.frontend in WITH_SCREENS:
            # Its layouts in maia-config (MAIA_CONFIG_DIR), the compositor's screens through
            # wlr-output-management
            env["MAIA_DISPLAYS_SOCKET"] = os.path.join(self.run_dir, "displays.sock")
            self.start([os.path.join(self.build, "cargo/debug/maia-displays-service")], env, "displays.log")
            self.wait_for(env["MAIA_DISPLAYS_SOCKET"], "maia-displays-service")

        # A copy of the frontend with the tested file in its shell/
        name, test, _ = FRONTENDS[self.frontend]
        frontend = os.path.join(self.work, "frontend", name)
        shutil.copytree(os.path.join(ROOT, "Maia/frontends", name), frontend, symlinks=True)
        with open(os.path.join(HERE, test)) as f:
            text = f.read().replace("@DRIVER@", "file://" + os.path.join(HERE, "driver.js"))
            text = text.replace("@COMMANDS@", "file://" + self.commands)
        source = os.path.join(frontend, "shell/_test.qml")
        with open(source, "w") as f:
            f.write(text)

        cenv = dict(env, QML_IMPORT_PATH=os.path.join(self.build, "qml"), LD_LIBRARY_PATH=os.path.join(self.build, "bin"),
                    QML_XHR_ALLOW_FILE_READ="1")
        client = self.start([os.path.join(self.build, "bin/appMaiaServer"), "--mode", "client", "--source", "file://" + source,
                             "--proxy-visible", "true", "-platform", "wayland"], cenv, None)
        threading.Thread(target=self.read, args=(client.stderr,), daemon=True).start()

    def read(self, stream):
        for raw in stream:
            line = raw.decode(errors="replace").rstrip()
            with self.cond:
                self.lines.append(line)
                i = line.find("TEST {")
                if i >= 0:
                    msg = json.loads(line[i + 5:])
                    self.reports[msg["n"]] = msg["data"]
                self.cond.notify_all()

    # --- The tested file ---

    def send(self, action, arg=""):
        self.counter += 1
        with open(self.commands, "w") as f:
            f.write(f"{self.counter} {action} {arg}")
        return self.counter

    def cmd(self, action, arg="", timeout=10):
        n = self.send(action, arg)
        end = time.time() + timeout
        with self.cond:
            while n not in self.reports:
                left = end - time.time()
                if left <= 0:
                    raise TimeoutError(f"no answer to {action}")
                self.cond.wait(left)
            return self.reports[n]

    def measure(self, action, arg="", before=0.3, after=0.8):
        """Frame times of an action: recording from `before` s ahead to `after` s after it"""
        self.cmd("record")
        time.sleep(before)
        if callable(action):
            action()
        else:
            self.send(action, arg)
        time.sleep(after)
        return self.cmd("stop")

    # --- Input (Wayfire's stipc) ---

    def ipc(self, method, data=None):
        s = socket.socket(socket.AF_UNIX)
        s.connect(self.ipc_socket)
        msg = json.dumps({"method": method, "data": data or {}}).encode()
        s.sendall(struct.pack("<I", len(msg)) + msg)
        size = struct.unpack("<I", s.recv(4))[0]
        out = b""
        while len(out) < size:
            out += s.recv(size - len(out))
        s.close()
        return json.loads(out)

    def click(self, x, y, button="BTN_LEFT"):
        self.ipc("stipc/move_cursor", {"x": x, "y": y})
        time.sleep(0.05)
        self.ipc("stipc/feed_button", {"combo": button, "mode": "full"})

    def right_click(self, x, y):
        self.click(x, y, "BTN_RIGHT")

    def drag(self, x1, y1, x2, y2, steps=12):
        """Press at (x1, y1), move in steps to (x2, y2), release"""
        self.ipc("stipc/move_cursor", {"x": x1, "y": y1})
        time.sleep(0.05)
        self.ipc("stipc/feed_button", {"combo": "BTN_LEFT", "mode": "press"})
        for i in range(1, steps + 1):
            self.ipc("stipc/move_cursor", {"x": x1 + (x2 - x1) * i / steps, "y": y1 + (y2 - y1) * i / steps})
            time.sleep(0.03)
        time.sleep(0.1)
        self.ipc("stipc/feed_button", {"combo": "BTN_LEFT", "mode": "release"})

    def key(self, name):
        self.ipc("stipc/feed_key", {"key": name, "state": True})
        self.ipc("stipc/feed_key", {"key": name, "state": False})

    def type_text(self, text, pause=0.12):
        for c in text:
            self.key("KEY_SPACE" if c == " " else "KEY_" + c.upper())
            time.sleep(pause)

    def views(self):
        return self.ipc("window-rules/list-views")

    # --- What the fake applications wrote ---

    def ran(self, count, timeout=5):
        end = time.time() + timeout
        got = []
        while time.time() < end:
            try:
                with open(os.path.join(self.work, "ran")) as f:
                    got = [l for l in f.read().split("\n") if l]
            except FileNotFoundError:
                pass
            if len(got) >= count:
                break
            time.sleep(0.05)
        return got


class Checks:
    """Expectations of a scenario: each one printed, all counted"""

    def __init__(self):
        self.failed = 0

    def __call__(self, ok, what, detail=""):
        print(("PASS  " if ok else "FAIL  ") + what + (f"  ({detail})" if detail else ""))
        if not ok:
            self.failed += 1

    def smooth(self, stats, what):
        brief = f"{stats['frames']} frames, longest {stats['max']} ms, p95 {stats['p95']} ms"
        self(stats["missed"] == 0, what + ": no frame missed", brief)

    def launched(self, lines, app):
        last = lines[-1] if lines else ""
        self(last.startswith(app + " token=") and len(last) > len(app + " token="), f"{app} started with an activation token", last)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("frontend", choices=sorted(FRONTENDS))
    parser.add_argument("--build", default=os.path.join(ROOT, "build-claude"))
    parser.add_argument("--scenario", help="another scenario (a file with run(h, check)), e.g. to measure one thing")
    parser.add_argument("--keep", action="store_true", help="leave the compositor and the processes running")
    args = parser.parse_args()

    h = Harness(args.frontend, os.path.abspath(args.build))
    checks = Checks()
    try:
        h.setup()
        spec = importlib.util.spec_from_file_location("scenario", args.scenario or os.path.join(HERE, FRONTENDS[args.frontend][2]))
        scenario = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(scenario)
        scenario.run(h, checks)
    except Exception as error:
        checks(False, "the scenario ran to its end", repr(error))
    finally:
        if not args.keep:
            h.stop_all()
        with open(os.path.join(h.work, "client.log"), "w") as f:
            f.write("\n".join(h.lines))
    warnings = [l for l in h.lines if "different thread" in l or "negative cache buffer" in l]
    checks(not warnings, "no warnings of threads or views in the log", "; ".join(warnings[:2]))
    print(f"\n{'FAILED: ' + str(checks.failed) if checks.failed else 'all passed'}; results in {h.work}")
    return 1 if checks.failed else 0


if __name__ == "__main__":
    sys.exit(main())
