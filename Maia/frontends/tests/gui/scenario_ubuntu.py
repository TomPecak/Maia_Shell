"""Ubuntu 24.04: the launcher lists and finds the applications and starts them, the dock shows
the favourites (taken over from maia.conf) and starts them (run.py)"""
import time


def run(h, check):
    for _ in range(100):
        try:
            st = h.cmd("state", timeout=2)
            if st["grid"]["count"] > 3 and st["favorites"]:
                break
        except TimeoutError:
            pass
        time.sleep(0.1)
    check(st["favorites"] == ["probe-turtle.desktop"], "the favourites of maia.conf are taken over", st["favorites"])
    check(st["dock"]["count"] == 1, "the dock shows them")
    check(st["grid"]["count"] > 3, "the launcher lists every application", st["grid"]["count"])
    h.cmd("shot", h.work + "/1-launcher.png")

    f = st["dock"]["first"]
    h.click(f["x"], f["y"])
    check.launched(h.ran(1), "turtle")

    h.click(st["search"]["x"], st["search"]["y"])
    h.type_text("striped")
    time.sleep(0.4)
    st = h.cmd("state")
    check(st["grid"]["names"][0] == "Probe Zebra", "the search finds by the generic name", st["grid"]["names"])
    if st["grid"]["names"][0] == "Probe Zebra":
        f = st["grid"]["first"]
        h.click(f["x"], f["y"])
        check.launched(h.ran(2), "zebra")

    h.cmd("favorite", "probe-zebra.desktop")
    time.sleep(0.4)
    st = h.cmd("state")
    check(st["dock"]["count"] == 2 and st["favorites"] == ["probe-turtle.desktop", "probe-zebra.desktop"], "a new favourite is in the dock", st["favorites"])
    h.cmd("unfavorite", "probe-turtle.desktop")
    time.sleep(0.4)
    st = h.cmd("state")
    check(st["dock"]["count"] == 1 and st["favorites"] == ["probe-zebra.desktop"], "an unpinned one leaves it", st["favorites"])
    h.cmd("shot", h.work + "/2-dock.png")
