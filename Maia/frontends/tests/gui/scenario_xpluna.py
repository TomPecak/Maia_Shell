"""XPLuna: the start menu shows its pinned applications (XPLuna's own list "startMenu") and
starts them, and lists every application (run.py)"""
import json
import os
import time


def run(h, check):
    for _ in range(100):
        try:
            st = h.cmd("state", timeout=2)
            if st["all"]["count"] > 3:
                break
        except TimeoutError:
            pass
        time.sleep(0.1)
    check(st["ids"] == [] and st["favorites"]["count"] == 0, "a list saved empty stays empty", st["ids"])
    h.cmd("favorite", "probe-turtle.desktop")
    time.sleep(0.4)
    st = h.cmd("state")
    check(st["favorites"]["names"] == ["Probe Żółw"], "a favourite added is in the start menu", st["favorites"]["names"])
    check(st["all"]["count"] > 3, "every application is listed", st["all"]["count"])
    h.cmd("shot", h.work + "/1-menu.png")

    f = st["favorites"]["first"]
    h.click(f["x"], f["y"])
    check.launched(h.ran(1), "turtle")

    h.cmd("favorite", "probe-zebra.desktop")
    time.sleep(0.4)
    st = h.cmd("state")
    check(st["favorites"]["names"] == ["Probe Żółw", "Probe Zebra"], "a new favourite is in the list", st["favorites"]["names"])
    h.cmd("unfavorite", "probe-turtle.desktop")
    time.sleep(0.4)
    st = h.cmd("state")
    check(st["favorites"]["names"] == ["Probe Zebra"], "a removed one leaves it", st["favorites"]["names"])
    with open(os.path.join(h.work, "maia-config", "maia-apps-service.json")) as f:
        saved = json.load(f)
    check(saved["pins"]["frontends"]["org.maia.xpluna"]["startMenu"] == ["probe-zebra.desktop"] and saved["favorites"] == [],
          "saved in XPLuna's own list, not in the favourites", saved)
