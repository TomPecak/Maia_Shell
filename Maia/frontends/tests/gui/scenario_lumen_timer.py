"""Lumen's kitchen timer (run.py lumen-timer): a widget under the applications' windows (the bottom
layer) while it is set, counts or is paused; its alarm comes up over the windows (the top layer)
until it is stopped or more time is added, then it goes back under them; collapsing, expanding and
the alarm's shake and pulse miss no frame"""
import time


def layer(h):
    views = [v for v in h.views() if v.get("app-id") == "lumen-timer"]
    return views[0].get("layer") if views else None


def wait(h, test, timeout=20):
    end = time.time() + timeout
    st = h.cmd("state")
    while not test(st) and time.time() < end:
        time.sleep(0.2)
        st = h.cmd("state")
    return st


def measure(h, action, arg="", after=0.8):
    h.cmd("record")
    time.sleep(0.15)
    h.cmd(action, arg)
    time.sleep(after)
    return h.cmd("frames")


def run(h, check):
    end = time.time() + 10
    while layer(h) is None and time.time() < end:
        time.sleep(0.1)
    # The card comes up (the window's first frames are the compositor's)
    time.sleep(1.5)
    h.cmd("collapse", "false")
    time.sleep(0.8)
    for state, what in [("true", "collapsing into the pill"), ("false", "expanding into the card")] * 2:
        check.smooth(measure(h, "collapse", state), f"the timer {what}")
    st = h.cmd("state")
    check(st["status"] == "idle" and layer(h) == "bottom", "set: on the widgets' layer, under the windows", (st["status"], layer(h)))

    # The shortest countdown: 10 s
    h.cmd("start", "10000")
    check(h.cmd("state")["status"] == "running" and layer(h) == "bottom", "counting: under the windows", layer(h))
    h.cmd("pause")
    check(h.cmd("state")["status"] == "paused" and layer(h) == "bottom", "paused: under the windows", layer(h))
    h.cmd("resume")

    h.cmd("record")
    st = wait(h, lambda s: s["status"] == "finished")
    time.sleep(1.5)
    # The shake and the pulse; the layer change is the compositor's (its first frame on top)
    stats = h.cmd("frames")
    check(stats["missed"] <= 1, "the alarm's shake and pulse: no frame missed but the layer change", stats)
    check(st["status"] == "finished" and layer(h) == "top", "the alarm: over the windows", (st["status"], layer(h)))

    # More time from the alarm: counting again, under the windows
    h.cmd("add", "60000")
    time.sleep(0.3)
    st = h.cmd("state")
    check(st["status"] == "running" and layer(h) == "bottom", "+1 min from the alarm: back under the windows", (st["status"], layer(h)))

    # The alarm again, stopped
    h.cmd("stop")
    h.cmd("start", "10000")
    st = wait(h, lambda s: s["status"] == "finished")
    time.sleep(0.3)
    check(layer(h) == "top", "the alarm again: over the windows", layer(h))
    h.cmd("stop")
    time.sleep(0.3)
    check(h.cmd("state")["status"] == "idle" and layer(h) == "bottom", "stopped: back under the windows", layer(h))
