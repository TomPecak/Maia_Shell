"""Ubuntu 24.04 (run.py ubuntu): the launcher lists and finds the applications and starts them; the
dock shows the pinned applications (Ubuntu's own list "dock") and the running ones in one column,
as GNOME's dash: a pinned application started from it gets its window on its button, in place,
with a running dot; one unpinned while it runs keeps a button after the pinned ones; "Pin to Dash"
adds to the list, which the service saves"""
import json
import os
import time


def wait(h, test, timeout=8):
    end = time.time() + timeout
    st = h.cmd("state")
    while not test(st) and time.time() < end:
        time.sleep(0.1)
        st = h.cmd("state")
    return st


def names(st):
    # Only the test's applications
    return [b["name"] for b in st["dock"] if b["name"].startswith("probe-")]


def button(st, name):
    return next((b for b in st["dock"] if b["name"] == name), None)


def saved(h):
    with open(os.path.join(h.work, "maia-config", "maia-apps-service.json")) as f:
        return json.load(f)


def run(h, check):
    for _ in range(100):
        try:
            st = h.cmd("state", timeout=2)
            if st["grid"]["count"] > 3:
                break
        except TimeoutError:
            pass
        time.sleep(0.1)
    st = wait(h, lambda s: names(s) == ["probe-window.desktop", "probe-zebra.desktop"])
    check(names(st) == ["probe-window.desktop", "probe-zebra.desktop"], "the dock shows its pinned list", names(st))
    check(all(b["dots"] == 0 for b in st["dock"] if b["name"].startswith("probe-")), "pinned, not running: no dot")
    check(st["grid"]["count"] > 3, "the launcher lists every application", st["grid"]["count"])
    h.cmd("shot", h.work + "/1-pinned.png")

    # Starting a pinned application: its window takes its button, with a dot
    place = button(st, "probe-window.desktop")["at"]
    h.click(place["x"], place["y"])
    st = wait(h, lambda s: (button(s, "probe-window.desktop") or {}).get("running"))
    b = button(st, "probe-window.desktop")
    check(b is not None and b["running"] and b["dots"] == 1, "the started application's window is its pinned button, one dot", b)
    check(names(st) == ["probe-window.desktop", "probe-zebra.desktop"], "no button came or went", names(st))
    check(b is not None and abs(b["at"]["y"] - place["y"]) < 1, "the button stayed in its place")
    lines = h.ran(1)
    check(any(l.startswith("window token=") and len(l) > len("window token=") for l in lines), "started with an activation token")
    h.cmd("shot", h.work + "/2-running.png")

    # A click on a pinned application without a window starts it
    zebra = button(st, "probe-zebra.desktop")["at"]
    check.smooth(h.measure(lambda: h.click(zebra["x"], zebra["y"]), before=0.2, after=0.8), "the dock at a click on a pinned button")
    check.launched(h.ran(2), "zebra")

    # "Pin to Dash": at the end of the pinned ones, saved in Ubuntu's own list
    h.cmd("pin", "probe-turtle.desktop")
    st = wait(h, lambda s: names(s) == ["probe-window.desktop", "probe-zebra.desktop", "probe-turtle.desktop"])
    check(names(st) == ["probe-window.desktop", "probe-zebra.desktop", "probe-turtle.desktop"], "pinned: at the end of the pinned", names(st))
    s = saved(h)
    check(s["pins"]["frontends"]["org.maia.ubuntu"]["dock"] == ["probe-window.desktop", "probe-zebra.desktop", "probe-turtle.desktop"]
          and s["favorites"] == [], "saved in Ubuntu's own list, not in the favourites", s)

    # Unpinned while it runs: its button stays, after the pinned ones; unpinned and not running: gone
    h.cmd("unpin", "probe-window.desktop")
    st = wait(h, lambda s: names(s) == ["probe-zebra.desktop", "probe-turtle.desktop", "probe-window.desktop"])
    check(names(st) == ["probe-zebra.desktop", "probe-turtle.desktop", "probe-window.desktop"],
          "unpinned while running: after the pinned ones", names(st))
    check((button(st, "probe-window.desktop") or {}).get("dots") == 1, "still running")
    h.cmd("unpin", "probe-turtle.desktop")
    st = wait(h, lambda s: "probe-turtle.desktop" not in names(s))
    check(names(st) == ["probe-zebra.desktop", "probe-window.desktop"], "unpinned, not running: its button goes", names(st))
    h.cmd("shot", h.work + "/3-dock.png")

    # The launcher: the search, a start
    h.click(st["search"]["x"], st["search"]["y"])
    h.type_text("striped")
    st = wait(h, lambda s: s["grid"]["names"][0] == "Probe Zebra")
    check(st["grid"]["names"][0] == "Probe Zebra", "the search finds by the generic name", st["grid"]["names"])
    if st["grid"]["names"][0] == "Probe Zebra":
        f = st["grid"]["first"]
        h.click(f["x"], f["y"])
        check.launched(h.ran(3), "zebra")
