"""Lumen's pinned applications (run.py lumen-pins): the taskbar's pinned buttons, starting one (its
window takes its button), dragging (another order; a running application dropped among the pinned
is pinned), the button's menu (unpin, close the window), the start menu's menu (unpin from Start,
pin to the taskbar, pin to Start) and dragging its tiles, the frames meanwhile"""
import json
import os
import time


def wait(h, what, test, timeout=8):
    end = time.time() + timeout
    st = h.cmd("state")
    while not test(st) and time.time() < end:
        time.sleep(0.1)
        st = h.cmd("state")
    return st


def names(st):
    return [b["name"] for b in st["taskbar"]]


def button(st, name):
    return next((b for b in st["taskbar"] if b["name"] == name), None)


def menu_item(items, text):
    return next((i for i in items if i["text"] == text), None)


def saved(h, panel):
    """A list of Lumen's (scope Frontend) in the apps service's file"""
    with open(os.path.join(h.work, "maia-config", "maia-apps-service.json")) as f:
        return json.load(f)["pins"]["frontends"].get("org.maia.lumen", {}).get(panel)


def run(h, check):
    # The pinned of the user's list, not running
    st = wait(h, "the pinned buttons", lambda s: names(s)[:2] == ["probe-window.desktop", "probe-zebra.desktop"])
    check(names(st) == ["probe-window.desktop", "probe-zebra.desktop"], "the taskbar shows the pinned applications", names(st))
    check(all(not b["running"] for b in st["taskbar"]), "pinned, not running: no running mark")
    h.cmd("shot", h.work + "/1-pinned.png")

    # Starting the pinned application: its window takes its button, in place
    place = button(st, "probe-window.desktop")["at"]
    h.cmd("record")
    h.click(place["x"], place["y"])
    st = wait(h, "the window", lambda s: (button(s, "probe-window.desktop") or {}).get("running"))
    stats = h.cmd("stop")
    window = button(st, "probe-window.desktop")
    check(window is not None and window["running"], "the started application's window is its pinned button")
    check(names(st) == ["probe-window.desktop", "probe-zebra.desktop"], "no button came or went", names(st))
    check(window is not None and abs(window["at"]["x"] - place["x"]) < 1, "the button stayed in its place",
          f"{place['x']} -> {window['at']['x'] if window else '?'}")
    lines = h.ran(1)
    check(any(l.startswith("window token=") and len(l) > len("window token=") for l in lines),
          "started with an activation token", lines[-1:] if lines else "")
    # A new window costs the compositor a frame now and then (a new client, its first buffer on the
    # GPU): reported, not checked; the taskbar's own part is checked below (a click without a window)
    print(f"INFO  the taskbar while an application with a window starts: longest {stats['max']} ms, "
          f"{stats['missed']} missed, slow {stats['slow']}")
    h.cmd("shot", h.work + "/2-running.png")

    # For comparison: the taskbar while nothing happens, and while a menu opens and closes
    time.sleep(0.5)
    print(f"INFO  idle: {h.measure(lambda: None, before=0.2, after=1.0)}")

    # A click on a pinned button of an application without a window: the taskbar's own part of a
    # start (the press, the launch through the service), without a new window in the compositor
    zebra = button(st, "probe-zebra.desktop")["at"]
    stats = h.measure(lambda: h.click(zebra["x"], zebra["y"]), before=0.2, after=0.8)
    check.launched(h.ran(2), "zebra")
    check.smooth(stats, "the taskbar at a click on a pinned button")

    # Dragging: a pinned button dropped before another one
    st = h.cmd("state")
    zebra, window = button(st, "probe-zebra.desktop")["at"], button(st, "probe-window.desktop")["at"]
    h.cmd("record")
    h.drag(zebra["x"], zebra["y"], window["x"] - 15, window["y"])
    st = wait(h, "dropped", lambda s: s["taskbarPins"] == ["probe-zebra.desktop", "probe-window.desktop"])
    check.smooth(h.cmd("stop"), "the taskbar while a button is dragged")
    check(st["taskbarPins"] == ["probe-zebra.desktop", "probe-window.desktop"], "dragged before another: pinned there", st["taskbarPins"])
    st = wait(h, "in place", lambda s: names(s) == ["probe-zebra.desktop", "probe-window.desktop"])
    check(names(st) == ["probe-zebra.desktop", "probe-window.desktop"], "the buttons in the new order", names(st))
    check(saved(h, "taskbar") == ["probe-zebra.desktop", "probe-window.desktop"], "the new order saved")

    # Unpinned while it runs: its button stays, after the pinned
    time.sleep(0.5)
    st = h.cmd("state")
    window = button(st, "probe-window.desktop")["at"]
    h.right_click(window["x"], window["y"])
    st = wait(h, "the menu", lambda s: menu_item(s["appMenu"], "Unpin from taskbar"))
    item = menu_item(st["appMenu"], "Unpin from taskbar")
    if item:
        h.click(item["at"]["x"], item["at"]["y"])
    st = wait(h, "unpinned", lambda s: s["taskbarPins"] == ["probe-zebra.desktop"])
    check(st["taskbarPins"] == ["probe-zebra.desktop"] and names(st) == ["probe-zebra.desktop", "probe-window.desktop"],
          "unpinned while it runs: it stays, after the pinned", (st["taskbarPins"], names(st)))

    # A running application dropped among the pinned: pinned there (once the menu's window is gone:
    # over the screen, it takes the clicks while it fades)
    st = wait(h, "the menu gone", lambda s: s["appMenu"] == [])
    time.sleep(0.2)
    zebra, window = button(st, "probe-zebra.desktop")["at"], button(st, "probe-window.desktop")["at"]
    h.drag(window["x"], window["y"], zebra["x"] - 15, zebra["y"])
    st = wait(h, "pinned by a drop", lambda s: s["taskbarPins"] == ["probe-window.desktop", "probe-zebra.desktop"])
    check(st["taskbarPins"] == ["probe-window.desktop", "probe-zebra.desktop"], "a running application dropped among the pinned is pinned",
          st["taskbarPins"])
    st = wait(h, "in place", lambda s: names(s) == ["probe-window.desktop", "probe-zebra.desktop"])
    check(names(st) == ["probe-window.desktop", "probe-zebra.desktop"], "and its button is there", names(st))
    check((button(st, "probe-window.desktop") or {}).get("running"), "still running")

    # The menu of a pinned button: unpin it (where the buttons are once they slid to their places)
    time.sleep(0.5)
    st = h.cmd("state")
    zebra = button(st, "probe-zebra.desktop")["at"]
    h.right_click(zebra["x"], zebra["y"])
    st = wait(h, "the menu", lambda s: menu_item(s["appMenu"], "Unpin from taskbar"))
    item = menu_item(st["appMenu"], "Unpin from taskbar")
    check(item is not None, "a pinned button's menu offers to unpin it", [i["text"] for i in st["appMenu"]])
    check(menu_item(st["appMenu"], "Close window") is None, "no 'Close window' while it does not run")
    if item:
        h.cmd("record")
        h.click(item["at"]["x"], item["at"]["y"])
        st = wait(h, "unpinned", lambda s: "probe-zebra.desktop" not in names(s))
        check.smooth(h.cmd("stop"), "the taskbar while a button goes")
        check(names(st) == ["probe-window.desktop"], "unpinned: its button goes", names(st))
        check(st["appMenu"] == [], "the menu closes")
        check(saved(h, "taskbar") == ["probe-window.desktop"], "the service saved it",
              saved(h, "taskbar"))

    # The start menu: its pinned tile's menu pins it to the taskbar
    h.cmd("show")
    time.sleep(0.8)
    win = [v for v in h.views() if v.get("app-id") == "lumen-start"][0]["geometry"]
    st = h.cmd("state")
    tile = next((t for t in st["startTiles"] if t["id"] == "probe-turtle.desktop"), None)
    check(tile is not None, "the start menu shows its pinned application", [t["id"] for t in st["startTiles"]])
    if tile:
        h.right_click(win["x"] + tile["at"]["x"], win["y"] + tile["at"]["y"])
        st = wait(h, "the start menu's menu", lambda s: menu_item(s["startMenuItems"], "Pin to taskbar"))
        texts = [i["text"] for i in st["startMenuItems"]]
        check(texts == ["Unpin from Start", "Pin to taskbar"], "a pinned tile's menu", texts)
        h.cmd("startShot", h.work + "/3-start-menu.png")
        item = menu_item(st["startMenuItems"], "Pin to taskbar")
        if item:
            h.click(win["x"] + item["at"]["x"], win["y"] + item["at"]["y"])
            st = wait(h, "pinned to the taskbar", lambda s: "probe-turtle.desktop" in names(s))
            check(names(st) == ["probe-window.desktop", "probe-turtle.desktop"], "pinned to the taskbar: at the end", names(st))
            check(st["startOpen"], "the start menu stays open")

    # A search result's menu pins it to Start (the same rows as All apps)
    h.click(win["x"] + 40, win["y"] + 40)  # the keyboard comes with a click into the card
    h.type_text("quoted")
    time.sleep(0.5)
    st = h.cmd("state")
    row = next((r for r in st["startRows"] if r["id"] == "probe-quoted.desktop"), None)
    check(row is not None, "the search finds the application", [r["id"] for r in st["startRows"]][:5])
    if row:
        h.right_click(win["x"] + row["at"]["x"], win["y"] + row["at"]["y"])
        st = wait(h, "the row's menu", lambda s: menu_item(s["startMenuItems"], "Pin to Start"))
        item = menu_item(st["startMenuItems"], "Pin to Start")
        check(item is not None, "an application's menu offers to pin it to Start", [i["text"] for i in st["startMenuItems"]])
        if item:
            h.click(win["x"] + item["at"]["x"], win["y"] + item["at"]["y"])
            st = wait(h, "pinned to Start", lambda s: "probe-quoted.desktop" in s["startPins"])
            check(st["startPins"] == ["probe-turtle.desktop", "probe-quoted.desktop"], "pinned to Start: at the end", st["startPins"])

    # Dragging a pinned tile before another one
    for _ in "quoted":
        h.key("KEY_BACKSPACE")
        time.sleep(0.05)
    time.sleep(0.5)
    st = h.cmd("state")
    tiles = {t["id"]: t["at"] for t in st["startTiles"]}
    if "probe-quoted.desktop" in tiles and "probe-turtle.desktop" in tiles:
        q, t = tiles["probe-quoted.desktop"], tiles["probe-turtle.desktop"]
        h.drag(win["x"] + q["x"], win["y"] + q["y"], win["x"] + t["x"] - 30, win["y"] + t["y"])
        st = wait(h, "dropped", lambda s: s["startPins"] == ["probe-quoted.desktop", "probe-turtle.desktop"])
        check(st["startPins"] == ["probe-quoted.desktop", "probe-turtle.desktop"], "a pinned tile dragged before another", st["startPins"])
        h.cmd("startShot", h.work + "/4-start-dragged.png")
    else:
        check(False, "both pinned tiles are shown", list(tiles))
    h.cmd("hide")
    time.sleep(0.5)

    # The running pinned application's menu: close its window; the button stays, not running
    time.sleep(0.3)
    st = h.cmd("state")
    window = button(st, "probe-window.desktop")["at"]
    h.right_click(window["x"], window["y"])
    st = wait(h, "the menu", lambda s: menu_item(s["appMenu"], "Close window"))
    item = menu_item(st["appMenu"], "Close window")
    check(item is not None and menu_item(st["appMenu"], "Unpin from taskbar") is not None,
          "a running pinned button's menu: unpin and close", [i["text"] for i in st["appMenu"]])
    if item:
        h.click(item["at"]["x"], item["at"]["y"])
        st = wait(h, "closed", lambda s: not (button(s, "probe-window.desktop") or {}).get("running", True))
        b = button(st, "probe-window.desktop")
        check(b is not None and not b["running"], "closed: the pinned button stays, not running", st["taskbar"])
        check(names(st) == ["probe-window.desktop", "probe-turtle.desktop"], "no button moved", names(st))
    h.cmd("shot", h.work + "/5-closed.png")
