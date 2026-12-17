"""A frontend on two screens (run.py lumen-screens / maia-screens): Wayfire headless with HEADLESS-1
(1280x800) and HEADLESS-2 (1920x1080) and the displays service, whose default layout makes the
larger one primary at 0,0. Every surface of the shell is on the primary screen, the wallpaper (a
background-layer surface) on both; another primary screen chosen moves them all, the wallpaper
stays on both; a third screen plugged in gets a wallpaper (and the default layout of three screens),
unplugged it goes and the primary screen chosen for two comes back."""
import time


def surfaces(h):
    """The shell's layer surfaces: (layer, output name) per surface"""
    out = []
    for v in h.views():
        if v.get("type") != "background" and not str(v.get("layer", "")).startswith(("background", "bottom", "top", "overlay")):
            continue
        out.append((v.get("layer"), v.get("output-name"), v.get("app-id"), v.get("mapped")))
    return out


def wait(h, test, timeout=10):
    end = time.time() + timeout
    got = surfaces(h)
    while not test(got) and time.time() < end:
        time.sleep(0.2)
        got = surfaces(h)
    return got


def on(got, output, background=False):
    """The surfaces on an output (background: those of the background layer, else the others)"""
    return [s for s in got if s[1] == output and s[3] and (s[0] == "background") == background]


def run(h, check):
    end = time.time() + 15
    st = h.cmd("state")
    while st.get("primary") != "HEADLESS-2" and time.time() < end:
        time.sleep(0.2)
        st = h.cmd("state")
    check(st.get("primary") == "HEADLESS-2", "the displays service makes the larger screen primary", st)

    got = wait(h, lambda g: on(g, "HEADLESS-2") and not on(g, "HEADLESS-1")
               and on(g, "HEADLESS-1", True) and on(g, "HEADLESS-2", True))
    check(len(on(got, "HEADLESS-2")) > 0 and not on(got, "HEADLESS-1"),
          "the shell's surfaces are on the primary screen", got)
    check(on(got, "HEADLESS-1", True) and on(got, "HEADLESS-2", True), "a wallpaper on each screen", got)
    shown = len(on(got, "HEADLESS-2"))

    # Another primary screen (as Maia Settings sets it)
    h.cmd("primary", "HEADLESS-1")
    got = wait(h, lambda g: len(on(g, "HEADLESS-1")) >= shown and not on(g, "HEADLESS-2"))
    check(len(on(got, "HEADLESS-1")) >= shown and not on(got, "HEADLESS-2"),
          "they move to the new primary screen", got)
    check(on(got, "HEADLESS-1", True) and on(got, "HEADLESS-2", True), "the wallpaper stays on both", got)
    # A window hidden while it moved (a flyout, a menu) opens on the new primary screen
    if h.frontend.startswith("lumen"):
        h.cmd("flyout", "start")
        got = wait(h, lambda g: [s for s in g if s[2] == "lumen-start" and s[3]])
        check([s for s in got if s[2] == "lumen-start" and s[1] == "HEADLESS-1"], "the start menu opens there", got)
        h.cmd("flyout", "")
        wait(h, lambda g: not [s for s in g if s[2] == "lumen-start" and s[3]])

    # A third screen plugged in, then unplugged
    h.ipc("wayfire/create-headless-output", {"width": 1024, "height": 768})
    got = wait(h, lambda g: on(g, "HEADLESS-3", True))
    check(on(got, "HEADLESS-3", True) and not on(got, "HEADLESS-3"), "a screen plugged in gets a wallpaper only", got)
    # (a new set of screens: the service's default for it, the larger screen primary)
    check(h.cmd("state").get("primary") == "HEADLESS-2", "three screens: their default layout", h.cmd("state"))
    h.ipc("wayfire/destroy-headless-output", {"output": "HEADLESS-3"})
    # The two screens again: the primary screen chosen for them comes back
    got = wait(h, lambda g: not [s for s in g if s[1] == "HEADLESS-3"] and len(on(g, "HEADLESS-1")) >= shown)
    check(not [s for s in got if s[1] == "HEADLESS-3"] and len(on(got, "HEADLESS-1")) >= shown,
          "unplugged: the shell is back on the primary screen chosen for two screens", (got, h.cmd("state")))

    # Back
    h.cmd("primary", "HEADLESS-2")
    got = wait(h, lambda g: len(on(g, "HEADLESS-2")) >= shown and not on(g, "HEADLESS-1"))
    check(len(on(got, "HEADLESS-2")) >= shown and not on(got, "HEADLESS-1"), "and back", got)
