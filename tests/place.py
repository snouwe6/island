"""Where the island is: following the window in use, visiting new ones, or staying at the top.

    tests/run python3 tests/place.py target/release/island [FOLDER FOR PICTURES]
"""
import time

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
HOME = (720, 6)


def at():
    now = state()
    return round(now["x"]), round(now["y"])


def windows():
    return json.loads(run("umbriel", "windows", "--json"))


def focus(window):
    run("umbriel", "msg", "window-focus", window["id"])
    time.sleep(0.7)


def click_place():
    """Click the row in the settings, wherever the panel is."""
    left = min(max(state()["x"] - 260, 8), 1440 - 520 - 8)
    click(*tab("settings", left, state()["y"]))
    click(left + 200, state()["y"] + 146 + 80 + 18)


keyboard = start_keyboard()
opened = [start_window()]
time.sleep(0.8)
opened.append(start_window())
time.sleep(0.8)
process = start_island()
first, second = sorted(windows(), key=lambda w: w["x"])

check("follows by default", state().get("place") == "follow", state().get("place"))
focus(first)
left = at()
focus(second)
right = at()
check("goes along to the window in use", right[0] - left[0] > 300 and right[1] > 6, (left, right))

island("open")
time.sleep(0.6)
before = at()
if PICTURES:
    run("grim", "-s", "2", f"{PICTURES}/place.png")
click_place()
now = state()
check("a click on the word changes it", now.get("place") == "visit", now.get("place"))
check("the panel stays under the pointer", at() == before and now["open"] == 1, (before, at()))
key("-M", "ctrl", "-k", "p", "-m", "ctrl")
check("so does Ctrl+P", state().get("place") == "top", state().get("place"))
time.sleep(0.4)
check("and the panel is still open", state()["open"] == 1)
island("close")
time.sleep(0.8)
check("at the top once it has closed", at() == HOME, at())
focus(first)
check("stays there when the focus changes", at() == HOME, at())

island("quit")
process.wait(3)
process = start_island()
check("remembers it after a restart", state().get("place") == "top", state().get("place"))

island("place", "visit")
time.sleep(0.5)
focus(second)
check("visiting ignores a change of focus", at() == HOME, at())
opened.append(start_window())
seen = []
for _ in range(35):
    seen.append(at())
    time.sleep(0.1)
check("visits a new window", max(y for _, y in seen) > 15 and any(x != 720 for x, _ in seen), max(seen, key=lambda p: p[1]))
check("and comes home", at() == HOME, at())

check("knows its words", "follow" in island("place", "moon"), island("place", "moon"))
island("sit", "on")
check("sit on still means follow", state().get("place") == "follow")
island("quit")
for window in opened:
    window.terminate()
keyboard.terminate()
finish()
