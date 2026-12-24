"""Icons and settings: the grid, names, tint, live settings and mistakes in them.

    tests/run python3 tests/icons.py target/release/island [FOLDER FOR PICTURES]

The programs and their icons are its own.
"""
import time

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
SETTINGS = os.environ["XDG_CONFIG_HOME"] + "/island/config.toml"
PALETTE = os.environ["XDG_RUNTIME_DIR"] + "/palette/colours.json"
LEFT, TOP = 720 - 260, 6  # the open panel's corner
def on_panel(x, y):
    """From a place on the panel to one on the screen."""
    return LEFT + x, TOP + y


def picture(name):
    if PICTURES:
        time.sleep(0.35)
        run("grim", "-s", "2", "-g", "440,0 560x456", f"{PICTURES}/{name}.png")


def settings(text):
    with open(SETTINGS + ".new", "w") as f:
        f.write(text)
    os.replace(SETTINGS + ".new", SETTINGS)
    time.sleep(0.25)


def wait_for_icons():
    start = time.time()
    while not state()["pictures"] and time.time() - start < 5:
        time.sleep(0.01)
    return f"{(time.time() - start) * 1000:.0f} ms"


def open_and_close(times):
    for _ in range(times):
        for name in ("open", "close"):
            island(name)
            time.sleep(0.2)


def place(column, row):
    """The middle of a place in the grid, on the panel."""
    return 16 + (column + 0.5) * 488 / 5, 146 + (row + 0.5) * 80


keyboard = start_keyboard()
window = start_window()
os.makedirs(os.path.dirname(PALETTE))
with open(os.environ["ISLAND_PALETTE"]) as f:
    colours = f.read()
with open(PALETTE, "w") as f:
    f.write(colours)
time.sleep(1)
OWN = {"XDG_DATA_HOME": own_programs(), "XDG_DATA_DIRS": "/nowhere"}
process = start_island(ISLAND_PALETTE=PALETTE, **OWN)
island("place", "top")  # the pointer has to know where the panel is

island("open")
time.sleep(0.6)
wait_for_icons()
check("starts as a list", not state()["grid"])
# The pointer slips off the panel, which takes the keyboard away, and comes straight back.
point(*on_panel(480, 300))
run("wlrctl", "pointer", "move", "-4000", "-4000")
time.sleep(0.05)
run("wlrctl", "pointer", "move", *map(str, on_panel(480, 300)))
time.sleep(0.8)
check("a pointer that slips off and comes back keeps it open", state()["open"] > 0.99, state()["open"])
run("wlrctl", "pointer", "move", "-4000", "-4000")
time.sleep(0.8)
check("one that stays away does not", state()["open"] < 0.01, state()["open"])
island("open")
time.sleep(0.6)
picture("1-list")
click(*tab("settings"))
click(*on_panel(200, 146 + 18))
check("the first row of the settings brings icons", state()["grid"])
click(*tab("programs"))
wait_for_icons()
picture("2-icons")
for arrow in ("Right", "Right", "Down"):
    key("-k", arrow)
check("arrows go both ways", state()["chosen"] == 7, state()["chosen"])
for arrow in ("Up", "Left"):
    key("-k", arrow)
check("and back", state()["chosen"] == 1)
point(*on_panel(*place(3, 2)))
check("pointing chooses", state()["chosen"] == 13, state()["chosen"])
chosen = state()["chosen"]
island("page", "settings")
click(*on_panel(200, 146 + 40 + 18))
check("the second tints", state()["tint"])
click(*tab("programs"))
time.sleep(0.3)
point(*on_panel(*place(3, 2)))
time.sleep(0.2)
wait_for_icons()
picture("3-tinted")
key("-M", "ctrl", "-k", "t", "-m", "ctrl")
check("Ctrl+T untints", not state()["tint"])
key("-M", "ctrl", "-k", "i", "-m", "ctrl")
check("Ctrl+I shows the list", not state()["grid"])
island("tint", "on")
picture("4-tinted-list")
island("apps", "icons")
key("alac")
check("typing searches", state()["found"][:1] == ["Alacritty"])
picture("5-search")
key("-k", "Escape")

frames = state()
for _ in range(10):
    for arrow in ("Down", "Down", "Up", "Right"):
        key("-k", arrow)
after = state()
check("keys animate", after["frames"] - frames["frames"] > 60, f"{after['frames'] - frames['frames']} pictures, {after['late'] - frames['late']} late")

settings('[colours]\naccent_from = "secondary"\nbackground_tint = 0.12\n[apps]\ncolumns = 6\nnames = false\n[panel]\nwidth = 600\ncorner = 20\n')
wait_for_icons()
check("settings work at once", state()["accent"] == [84, 121, 149], state()["accent"])
picture("6-settings")
settings("[apps]\ncolums = 6\n")
trouble = state()["trouble"] or ""
check("a mistake is explained", "line 2" in trouble and "colums" in trouble, trouble)
check("and the last good settings stay", state()["accent"] == [84, 121, 149])
picture("7-mistake")
settings("")
check("an empty file means the defaults", state()["accent"] == [147, 172, 189] and state()["trouble"] is None)
with open(PALETTE, "w") as f:
    f.write(colours.replace("#93acbd", "#d2792c"))
time.sleep(0.25)
check("another wallpaper colours it at once", state()["accent"] == [210, 121, 44])
wait_for_icons()
picture("8-other-wallpaper")

island("quit")
process.wait(3)
process = start_island(ISLAND_PALETTE=PALETTE, **OWN)
check("remembers icons and tint", state()["grid"] and state()["tint"])
before = own_memory(process)
open_and_close(20)
first = own_memory(process)
open_and_close(20)
check("memory does not grow", own_memory(process) - first < 0.5, f"{before} -> {first} -> {own_memory(process)} MB")
island("quit")
keyboard.terminate()
window.terminate()
finish()
