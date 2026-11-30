"""XPLuna: the start menu shows the favourites (taken over from maia.conf) and starts them, and
lists every application (run.py)"""
import time


def run(h, check):
    for _ in range(100):
        try:
            st = h.cmd("state", timeout=2)
            if st["all"]["count"] > 3 and st["ids"]:
                break
        except TimeoutError:
            pass
        time.sleep(0.1)
    check(st["ids"] == ["probe-turtle.desktop"], "the favourites of maia.conf are taken over", st["ids"])
    check(st["favorites"]["names"] == ["Probe Żółw"], "the start menu shows them", st["favorites"]["names"])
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
