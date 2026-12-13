"""Maia's widgets (run.py maia-widgets): the clock in the top right corner in each style, light and
dark (screenshots to look at), the style switched by its button under the pointer, the frames"""
import time


def wait(h, test, timeout=5):
    end = time.time() + timeout
    st = h.cmd("state")
    while not test(st) and time.time() < end:
        time.sleep(0.1)
        st = h.cmd("state")
    return st


def run(h, check):
    time.sleep(1.5)
    styles = ["analog", "digital", "calendar", "wide"]
    for dark in ["false", "true"]:
        h.cmd("dark", dark)
        for style in styles:
            h.cmd("style", style)
            time.sleep(0.6)
            h.cmd("shot", f"{h.work}/{'dark' if dark == 'true' else 'light'}-{style}.png")
    h.cmd("dark", "false")
    h.cmd("style", "analog")
    time.sleep(0.6)

    st = h.cmd("state")
    card = st["card"]
    check(card["width"] == card["height"] == 160, "a small widget: one unit", card)
    check(abs(card["x"] + card["width"] - (1280 - 20)) < 1 and abs(card["y"] - 20) < 1, "in the top right corner", card)

    # Under the pointer: the switch shows; a click on it: the next style
    h.ipc("stipc/move_cursor", {"x": card["x"] + 80, "y": card["y"] + 80})
    st = wait(h, lambda s: s["hovered"])
    check(st["hovered"], "the pointer over the card")
    time.sleep(0.3)
    h.cmd("shot", f"{h.work}/hover.png")
    button = (card["x"] + card["width"] - 8 - 14, card["y"] + 8 + 14)
    for expected in styles[1:] + styles[:1]:
        h.cmd("record")
        time.sleep(0.1)
        h.click(*button)
        time.sleep(0.6)
        stats = h.cmd("stop")
        st = h.cmd("state")
        check(st["style"] == expected, f"the switch: {expected}", st["style"])
        check.smooth(stats, f"switching to {expected}")
    st = h.cmd("state")
    check(st["card"]["width"] == 160, "back to a small one", st["card"])
