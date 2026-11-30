"""Maia's App Library: opening, scrolling, searching, starting, hovering (run.py)"""
import time

PROBES = ["Probe Żółw", "Probe Zebra", "Probe Quoted"]


def run(h, check):
    for _ in range(100):
        try:
            if h.cmd("state", timeout=2)["grid"]["count"] > len(PROBES):
                break
        except TimeoutError:
            pass
        time.sleep(0.1)
    time.sleep(0.5)

    first = h.measure("show", after=0.9)
    print(f"INFO  first opening: longest {first['max']} ms, {first['missed']} missed")
    st = h.cmd("state")
    check("input" in st["focus"].lower() or "text" in st["focus"].lower(), "the search field has the keyboard", st["focus"])
    check(st["grid"]["delegates"] < st["grid"]["count"], "only the icons in sight are built",
          f"{st['grid']['delegates']} of {st['grid']['count']}")
    h.cmd("shot", h.work + "/1-open.png")
    h.key("KEY_ESC")
    time.sleep(0.8)
    check(not h.cmd("state")["open"], "Escape closes it")
    check.smooth(h.measure("show", after=0.9), "opening again")

    cold = h.measure("scroll", "2000", after=2.3)
    print(f"INFO  first scroll (icons not loaded yet): longest {cold['max']} ms, {cold['missed']} missed")
    check.smooth(h.measure("scroll", "2000", after=2.3), "scrolling all applications")

    cold = h.measure(lambda: h.type_text("probe", 0.2), after=0.3)
    print(f"INFO  first search (new texts laid out): longest {cold['max']} ms, {cold['missed']} missed")
    h.key("KEY_ESC")
    time.sleep(0.4)
    check.smooth(h.measure(lambda: h.type_text("probe", 0.2), after=0.3), "typing a search")
    st = h.cmd("state")
    check(st["grid"]["names"][:3] == PROBES, "the best matches first (shorter names first)", st["grid"]["names"][:3])
    check(st["grid"]["current"] == 0, "the best match is selected")
    h.cmd("shot", h.work + "/2-search.png")
    launch = h.measure(lambda: h.key("KEY_ENTER"), before=0.2, after=0.6)
    check.launched(h.ran(1), "turtle")
    check.smooth(launch, "the panel dissolving after a start")
    check(not h.cmd("state")["open"], "the panel closes after starting")

    h.cmd("show")
    time.sleep(0.9)
    h.type_text("zolw")
    time.sleep(0.3)
    check(h.cmd("state")["grid"]["names"] == ["Probe Żółw"], "'zolw' finds 'Żółw'")
    h.key("KEY_ESC")
    time.sleep(0.2)
    st = h.cmd("state")
    check(st["open"] and st["grid"]["count"] > len(PROBES), "the first Escape clears the search")
    h.type_text("striped")
    time.sleep(0.3)
    st = h.cmd("state")
    check(st["grid"]["names"] == ["Probe Zebra"], "the generic name is searched", st["grid"]["names"])
    if st["grid"]["names"][:1] == ["Probe Zebra"]:
        f = st["grid"]["first"]
        h.click(f["x"] + f["width"] / 2, f["y"] + f["height"] / 2)
        check.launched(h.ran(2), "zebra")

    h.cmd("show")
    time.sleep(0.9)
    g = h.cmd("state")["grid"]["geometry"]

    def hover():
        for i in range(6):
            h.ipc("stipc/move_cursor", {"x": g["x"] + 56 + 112 * i, "y": g["y"] + 58})
            time.sleep(0.25)
    check.smooth(h.measure(hover, after=0.3), "hovering the icons")
