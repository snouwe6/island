"""The battery on the open panel: always there, top right. Outside it never is.

    tests/run python3 tests/header.py target/release/island [FOLDER FOR PICTURES]
"""
import pathlib

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
BOX = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
POWER, SETTINGS = BOX / "power", BOX / "config/island/config.toml"
INSIDE = (931, 42)  # in the symbol, at its left end, where even a little is seen


def picture(name):
    if PICTURES:
        run("grim", "-s", "2", "-g", "440,0 560x460", f"{PICTURES}/{name}.png")


def becomes(percent, plugged):
    (POWER / "AC/online").write_text(f"{int(plugged)}\n")
    (POWER / "BAT0/capacity").write_text(f"{percent}\n")
    (POWER / "BAT0/status").write_text("Charging\n" if plugged else "Discharging\n")


def look(percent, plugged):
    """Let it notice, and wait until the message about it is over."""
    becomes(percent, plugged)
    island("reload")
    time.sleep(1.4)


def settings(text):
    SETTINGS.write_text(QUICK + text)
    time.sleep(0.4)


def symbol():
    """Its lower edge is one line; letters in that place are not."""
    return all(max(colour(x, 46)) > 90 for x in range(932, 947, 2))


def near(one, other):
    return all(abs(a - b) < 12 for a, b in zip(one, other))


QUICK = "[messages]\nseconds = 0.4\nlow_seconds = 0.5\n"
for device, kind in (("AC", "Mains"), ("BAT0", "Battery")):
    (POWER / device).mkdir(parents=True)
    (POWER / device / "type").write_text(kind + "\n")
SETTINGS.parent.mkdir(parents=True, exist_ok=True)
SETTINGS.write_text(QUICK)
becomes(82, False)
process = start_island(ISLAND_POWER=str(POWER))
keyboard = start_keyboard()
check("the closed clock never carries it", state()["width"] == 84, state()["width"])

island("open")
time.sleep(0.8)
check("open, it is there", symbol() and min(colour(*INSIDE)) > 180, colour(*INSIDE))
picture("header")
look(82, True)
accent = tuple(state()["accent"])
check("in the accent with a charger", near(colour(*INSIDE), accent), (colour(*INSIDE), accent))
picture("header-plugged")
becomes(70, False)
island("reload")
time.sleep(0.35)
picture("header-unplugged-now")
island("volume", "40")
time.sleep(0.35)
picture("header-volume")
look(12, False)
red, green, blue = colour(*INSIDE)
check("red when it is low", red > 180 and red > 1.6 * blue, (red, green, blue))
picture("header-low")

settings("[panel]\nbattery = false\n")
check("a setting takes it away", not symbol())
picture("header-without")
settings("[panel]\nwidth = 400\n")
picture("header-narrow")
island("close")
time.sleep(0.8)
check("closed again, only the time", state()["width"] == 84, state()["width"])
island("quit")
process.wait(3)

# A computer without a battery keeps the weekday in its own line.
SETTINGS.write_text(QUICK)
process = start_island(ISLAND_POWER=str(BOX / "nothing"))
island("open")
time.sleep(0.8)
check("no battery, no symbol", state()["battery"] is None and state()["open"] == 1 and not symbol())
picture("header-no-battery")
island("quit")
process.wait(3)
finish()
