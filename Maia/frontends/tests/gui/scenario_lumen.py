"""Lumen's start menu: opening, the pages, scrolling, searching, starting (run.py)"""
import time

PROBES = ["Probe Żółw", "Probe Zebra", "Probe Quoted"]


def run(h, check):
    for _ in range(100):
        if h.cmd("state")["all"]["count"] > len(PROBES):
            break
        time.sleep(0.1)

    first = h.measure("show")
    print(f"INFO  first opening (the window's first frame): longest {first['max']} ms")
    h.cmd("hide")
    time.sleep(0.5)
    check.smooth(h.measure("show"), "opening again")
    win = [v for v in h.views() if v.get("app-id") == "lumen-start"][0]["geometry"]
    X, Y = win["x"], win["y"]
    h.cmd("shot", h.work + "/1-home.png")
    h.click(X + 40, Y + 40)  # the keyboard comes with a click into the card

    for page in ["all", "home", "all"]:
        check.smooth(h.measure("page", page), f"switching to the page '{page}'")
    st = h.cmd("state")
    check(st["all"]["count"] > len(PROBES), "all applications are listed", f"{st['all']['count']}")
    check(st["all"]["delegates"] < st["all"]["count"], "only the rows in sight are built", f"{st['all']['delegates']} rows")
    h.cmd("shot", h.work + "/2-all.png")

    cold = h.measure("scroll", "2000", after=2.3)
    print(f"INFO  first scroll (icons not loaded yet): longest {cold['max']} ms, {cold['missed']} missed")
    check.smooth(h.measure("scroll", "2000", after=2.3), "scrolling all applications")

    cold = h.measure(lambda: h.type_text("probe", 0.2), after=0.3)
    print(f"INFO  first search (new texts laid out): longest {cold['max']} ms, {cold['missed']} missed")
    for _ in "probe":
        h.key("KEY_BACKSPACE")
        time.sleep(0.1)
    time.sleep(0.4)
    check.smooth(h.measure(lambda: h.type_text("probe", 0.2), after=0.3), "typing a search")
    st = h.cmd("state")
    check(st["results"]["names"][:3] == PROBES, "the best matches first (shorter names first)", st["results"]["names"][:3])
    check(st["results"]["current"] == 0, "the best match is selected")
    h.cmd("shot", h.work + "/3-search.png")
    h.key("KEY_ENTER")
    check.launched(h.ran(1), "turtle")
    time.sleep(0.5)
    check(not h.cmd("state")["open"], "the menu closes after starting")

    h.cmd("show")
    time.sleep(0.6)
    h.click(X + 40, Y + 40)
    h.type_text("zolw")
    time.sleep(0.3)
    check(h.cmd("state")["results"]["names"] == ["Probe Żółw"], "'zolw' finds 'Żółw'")
    h.cmd("hide")
    time.sleep(0.5)
    h.cmd("show")
    time.sleep(0.6)
    check(h.cmd("state")["results"]["count"] == 0, "the search is empty when the menu opens again")
    h.click(X + 40, Y + 40)
    h.type_text("striped")
    time.sleep(0.3)
    st = h.cmd("state")
    check(st["results"]["names"] == ["Probe Zebra"], "the generic name is searched", st["results"]["names"])
    # Only a fake application is ever clicked
    if st["results"]["names"][:1] == ["Probe Zebra"]:
        f = st["results"]["first"]
        h.click(X + f["x"] + f["width"] / 2, Y + f["y"] + f["height"] / 2)
        check.launched(h.ran(2), "zebra")
