"""Maia's widgets (run.py maia-widgets): the clock in the top right corner in each style and
material, light and dark (screenshots to look at); under the pointer its buttons switch the style
and the material; the frames meanwhile"""
import time

STYLES = ["analog", "digital", "calendar", "stacked", "ring", "wide"]
MATERIALS = ["classic", "inverse", "glass", "sunset", "night", "ocean"]


def wait(h, test, timeout=5):
    end = time.time() + timeout
    st = h.cmd("state")
    while not test(st) and time.time() < end:
        time.sleep(0.1)
        st = h.cmd("state")
    return st


def run(h, check):
    time.sleep(1.5)
    for dark in ["false", "true"]:
        h.cmd("dark", dark)
        for material in MATERIALS:
            h.cmd("material", material)
            for style in STYLES:
                h.cmd("style", style)
                time.sleep(0.45)
                h.cmd("shot", f"{h.work}/{'dark' if dark == 'true' else 'light'}-{material}-{style}.png")
    h.cmd("dark", "false")
    h.cmd("material", "classic")
    h.cmd("style", "analog")
    time.sleep(0.6)

    st = h.cmd("state")
    card = st["card"]
    check(card["width"] == card["height"] == 160, "a small widget: one unit", card)
    check(abs(card["x"] + card["width"] - (1280 - 20)) < 1 and abs(card["y"] - 20) < 1, "in the top right corner", card)

    # Under the pointer: the buttons show; a click on them: the next style, the next material
    h.ipc("stipc/move_cursor", {"x": card["x"] + 80, "y": card["y"] + 80})
    st = wait(h, lambda s: s["hovered"])
    check(st["hovered"], "the pointer over the card")
    time.sleep(0.3)
    h.cmd("shot", f"{h.work}/hover.png")
    for expected in STYLES[1:] + STYLES[:1]:
        button = h.cmd("state")["styleButton"]
        h.cmd("record")
        time.sleep(0.1)
        h.click(button["x"], button["y"])
        time.sleep(0.6)
        stats = h.cmd("stop")
        st = h.cmd("state")
        check(st["style"] == expected, f"the style button: {expected}", st["style"])
        check.smooth(stats, f"switching to {expected}")
    for expected in MATERIALS[1:] + MATERIALS[:1]:
        button = h.cmd("state")["materialButton"]
        h.cmd("record")
        time.sleep(0.1)
        h.click(button["x"], button["y"])
        time.sleep(0.6)
        stats = h.cmd("stop")
        st = h.cmd("state")
        check(st["material"] == expected, f"the material button: {expected}", st["material"])
        check.smooth(stats, f"switching to {expected}")
    st = h.cmd("state")
    check(st["card"]["width"] == 160, "back to a small one", st["card"])
