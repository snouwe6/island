"""The panel with a pointer and two fingers, over a window that wants the focus too.

    tests/run python3 tests/touch.py target/release/island
"""
import time

from helpers import *

MIDDLE = 720
TOP = 6  # of the panel


def row(n):
    """Height of a row in the list, on the screen."""
    return TOP + 146 + 40 * n + 18


# Ten programs that only leave a file behind when they run.
box = os.environ["XDG_RUNTIME_DIR"] + "/apps"
programs = box + "/applications"
os.makedirs(programs)
for letter in "ABCDEFGHIJ":
    with open(f"{programs}/App{letter}.desktop", "w") as f:
        f.write(f"[Desktop Entry]\nType=Application\nName=App{letter}\nExec=touch {box}/ran-App{letter}\n")

keyboard = start_keyboard()
window = start_window()
time.sleep(1)
process = start_island(XDG_DATA_HOME=box, XDG_DATA_DIRS="/nowhere")
island("place", "top")  # the pointer has to know where the panel is
time.sleep(0.5)

click(MIDDLE, 20)
time.sleep(0.7)
check("a click on the clock opens it", state()["open"] > 0.98)
check("and it takes the keyboard", state()["keyboard"])
point(MIDDLE, row(1))
check("pointing at the second row chooses it", state()["chosen"] == 1, state()["chosen"])
point(MIDDLE, row(3))
check("and the fourth", state()["chosen"] == 3, state()["chosen"])
point(MIDDLE, 110)
check("the search field leaves the choice alone", state()["chosen"] == 3)

point(MIDDLE, row(1))
scroll(5, 9)
check("45 of scrolling moves two rows", state()["chosen"] == 3 and state()["open"] == 1, state()["chosen"])
scroll(-5, 9)
check("and back", state()["chosen"] == 1, state()["chosen"])
scroll(15, 20)
check("stops at the last, which is Log out", state()["chosen"] == 10, state()["chosen"])
scroll(-15, 20)
check("stops at the first, still open", state()["chosen"] == 0 and state()["open"] == 1, state()["chosen"])

key("app")
time.sleep(0.2)
check("typing goes on in between", state()["query"] == "app")
click(MIDDLE, row(2))
time.sleep(0.6)
ran = [name for name in os.listdir(box) if name.startswith("ran")]
check("a click runs the program under the pointer", ran == ["ran-AppC"], ran)
check("and the panel closes", state()["open"] == 0)

island("open")
time.sleep(0.7)
point(MIDDLE, 60)
scroll(15, 20)
time.sleep(0.6)
check("two fingers above the list shut it", state()["open"] == 0, state()["open"])

used, frames = processor_time(process), state()["drawn"]
time.sleep(1.5)
check("rests", state()["drawn"] - frames <= 1 and processor_time(process) - used <= 10)
island("quit")
process.wait(3)
keyboard.terminate()
window.terminate()
finish()
