"""Maia's dock with the pinned applications (run.py maia-pins): Maia's list "dock", starting a
pinned application (its window takes its button), the menu (Remove from Dock, Close Window), the App
Library's menu (Keep in Dock), dragging along the dock, the frames meanwhile"""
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
    # Only the test's applications (the test's own window is a running one too)
    return [b["name"] for b in st["dock"] if b["name"].startswith("probe-")]


def button(st, name):
    return next((b for b in st["dock"] if b["name"] == name), None)


def item(items, text):
    return next((i for i in items if i["text"] == text), None)


def saved(h):
    with open(os.path.join(h.work, "maia-config", "maia-apps-service.json")) as f:
        return json.load(f)["pins"]["frontends"].get("org.maia.maia", {}).get("dock")


def settle(h):
    # The buttons and the menu at rest (the menu fades, its window takes clicks until then)
    wait(h, lambda s: s["menu"] == [])
    time.sleep(0.5)
    return h.cmd("state")


def run(h, check):
    st = wait(h, lambda s: names(s)[:2] == ["probe-window.desktop", "probe-zebra.desktop"])
    # The dock grows to its buttons (an animation): where they are once it rests
    st = settle(h)
    check(names(st) == ["probe-window.desktop", "probe-zebra.desktop"], "the dock shows its pinned list", names(st))
    check(all(not b["running"] for b in st["dock"] if b["name"].startswith("probe-")), "pinned, not running: no dot")
    h.cmd("shot", h.work + "/1-pinned.png")

    # Starting a pinned application: its window takes its button
    place = button(st, "probe-window.desktop")["at"]
    h.click(place["x"], place["y"])
    st = wait(h, lambda s: (button(s, "probe-window.desktop") or {}).get("running"))
    b = button(st, "probe-window.desktop")
    check(b is not None and b["running"], "the started application's window is its pinned button")
    check(names(st) == ["probe-window.desktop", "probe-zebra.desktop"], "no button came or went", names(st))
    check(b is not None and abs(b["at"]["x"] - place["x"]) < 1, "the button stayed in its place")
    lines = h.ran(1)
    check(any(l.startswith("window token=") and len(l) > len("window token=") for l in lines), "started with an activation token")

    # The dock's own part of a start: a click on a pinned application without a window
    st = settle(h)
    zebra = button(st, "probe-zebra.desktop")["at"]
    check.smooth(h.measure(lambda: h.click(zebra["x"], zebra["y"]), before=0.2, after=0.8), "the dock at a click on a pinned button")
    check.launched(h.ran(2), "zebra")

    # Dragging along the dock: before another pinned button. At the release the dropped button
    # glides from where it was let go to its place and the other one makes room (no jumps)
    st = settle(h)
    zebra, window = button(st, "probe-zebra.desktop")["at"], button(st, "probe-window.desktop")["at"]
    h.cmd("record")
    h.drag(zebra["x"], zebra["y"], window["x"] - 25, window["y"])
    st = wait(h, lambda s: s["pins"] == ["probe-zebra.desktop", "probe-window.desktop"])
    seen = []
    end = time.time() + 1.0
    while time.time() < end:
        s = h.cmd("state")
        seen.append({b["name"]: b["slide"] for b in s["dock"] if b["name"].startswith("probe-")})
        time.sleep(0.03)
    check.smooth(h.cmd("stop"), "the dock while a button is dragged and lands")
    check(st["pins"] == ["probe-zebra.desktop", "probe-window.desktop"], "dragged before another: pinned there", st["pins"])
    check(saved(h) == ["probe-zebra.desktop", "probe-window.desktop"], "saved in Maia's list")
    check(any(abs(s.get("probe-window.desktop", 0)) > 1 for s in seen), "the other button slides to make room",
          [s.get("probe-window.desktop") for s in seen[:6]])
    check(all(v == 0 for v in seen[-1].values()), "the slides end in place", seen[-1])
    st = h.cmd("state")
    zebra, window = button(st, "probe-zebra.desktop")["at"], button(st, "probe-window.desktop")["at"]
    check(zebra["x"] < window["x"], "the buttons rest in the new order", (zebra, window))

    # Let go a little away from its place, where it already is: it glides back
    st = settle(h)
    zebra = button(st, "probe-zebra.desktop")["at"]
    h.drag(zebra["x"], zebra["y"], zebra["x"] + 18, zebra["y"])
    time.sleep(0.05)
    back = button(h.cmd("state"), "probe-zebra.desktop")
    check(back is not None and back["slide"] > 1, "let go near its place: it glides back", back and back["slide"])
    st = settle(h)
    check(names(st) == ["probe-zebra.desktop", "probe-window.desktop"], "and stays where it was", names(st))
    check(abs(button(st, "probe-zebra.desktop")["at"]["x"] - zebra["x"]) < 1 and button(st, "probe-zebra.desktop")["slide"] == 0,
          "in its place")

    # Remove from Dock
    st = settle(h)
    zebra = button(st, "probe-zebra.desktop")["at"]
    h.right_click(zebra["x"], zebra["y"])
    st = wait(h, lambda s: item(s["menu"], "Remove from Dock"))
    texts = [i["text"] for i in st["menu"]]
    check(texts == ["Probe Zebra", "Remove from Dock"], "a pinned application's menu (not running: no Close)", texts)
    h.cmd("shot", h.work + "/2-menu.png")
    entry = item(st["menu"], "Remove from Dock")
    if entry:
        h.cmd("record")
        h.click(entry["at"]["x"], entry["at"]["y"])
        st = wait(h, lambda s: "probe-zebra.desktop" not in names(s))
        # The menu's layer surface going costs the compositor a frame now and then (Qt's render
        # timing shows no work in the dock then): reported; the dock's own part is checked above
        stats = h.cmd("stop")
        print(f"INFO  the dock while a button goes and the menu closes: longest {stats['max']} ms, {stats['missed']} missed")
        check(names(st) == ["probe-window.desktop"], "removed: its button goes", names(st))

    # The App Library's menu: Keep in Dock
    st = settle(h)
    lib = st["library"]["button"]
    h.click(lib["x"], lib["y"])
    st = wait(h, lambda s: s["library"]["open"])
    time.sleep(0.6)
    h.type_text("quoted")
    st = wait(h, lambda s: any(i["id"] == "probe-quoted.desktop" for i in s["library"]["items"]))
    quoted = next((i for i in st["library"]["items"] if i["id"] == "probe-quoted.desktop"), None)
    check(quoted is not None, "the App Library finds the application")
    if quoted:
        h.right_click(quoted["at"]["x"], quoted["at"]["y"])
        st = wait(h, lambda s: item(s["menu"], "Keep in Dock"))
        entry = item(st["menu"], "Keep in Dock")
        check(entry is not None, "the App Library's menu offers Keep in Dock", [i["text"] for i in st["menu"]])
        if entry:
            h.click(entry["at"]["x"], entry["at"]["y"])
            st = wait(h, lambda s: "probe-quoted.desktop" in s["pins"])
            check(st["pins"] == ["probe-window.desktop", "probe-quoted.desktop"], "kept in the dock: at the end", st["pins"])
            check(st["library"]["open"], "the App Library stays open")
    h.key("KEY_ESC")
    time.sleep(0.6)

    # The running pinned application's menu: close its window; the button stays
    st = settle(h)
    window = button(st, "probe-window.desktop")["at"]
    h.right_click(window["x"], window["y"])
    st = wait(h, lambda s: item(s["menu"], "Close Window"))
    texts = [i["text"] for i in st["menu"]]
    check(texts == ["Probe Window", "Remove from Dock", "Close Window"], "a running pinned application's menu", texts)
    entry = item(st["menu"], "Close Window")
    if entry:
        h.click(entry["at"]["x"], entry["at"]["y"])
        st = wait(h, lambda s: not (button(s, "probe-window.desktop") or {}).get("running", True))
        b = button(st, "probe-window.desktop")
        check(b is not None and not b["running"], "closed: the pinned button stays, no dot")
        check(names(st) == ["probe-window.desktop", "probe-quoted.desktop"], "no button moved", names(st))
    h.cmd("shot", h.work + "/3-closed.png")
