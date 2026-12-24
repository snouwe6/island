"""The battery: beside the time when the charger comes or goes, and when it is low.

    tests/run python3 tests/battery.py target/release/island [FOLDER FOR PICTURES]

The battery is the test's own. The kernel cannot be made to announce it, so `reload` makes the island
look; the announcements themselves are tried by hand, see tests/README.md.
"""
import pathlib

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
BOX = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
POWER, LIGHT = BOX / "power", BOX / "light"
SETTINGS = BOX / "config/island/config.toml"
MIDDLE, TOP = 720, 6
SHORT = '[messages]\nlow_seconds = 2\n'


def picture(name):
    if PICTURES:
        run("grim", "-s", "3", "-g", "520,0 400x110", f"{PICTURES}/{name}.png")


def power(percent, plugged):
    (POWER / "AC/online").write_text(f"{int(plugged)}\n")
    (POWER / "BAT0/capacity").write_text(f"{percent}\n")
    (POWER / "BAT0/status").write_text("Charging\n" if plugged else "Discharging\n")


def becomes(percent, plugged):
    power(percent, plugged)
    island("reload")
    time.sleep(0.5)


def message():
    return state().get("message")


def settle(seconds=2.6):
    time.sleep(seconds)


def settings(text):
    SETTINGS.write_text(text)
    time.sleep(0.4)


for device, kind in (("AC", "Mains"), ("BAT0", "Battery")):
    (POWER / device).mkdir(parents=True)
    (POWER / device / "type").write_text(kind + "\n")
LIGHT.mkdir()
for file, number in (("max_brightness", 1000), ("brightness", 500), ("actual_brightness", 500)):
    (LIGHT / file).write_text(f"{number}\n")
SETTINGS.parent.mkdir(parents=True, exist_ok=True)
SETTINGS.write_text(SHORT)
power(64, True)
process = start_island(ISLAND_POWER=str(POWER), ISLAND_BACKLIGHT=str(LIGHT))

now = state()
check("it knows the battery", (now.get("battery"), now.get("plugged")) == (64, True), now)
check("starting shows nothing", now["message"] is None, now["message"])

becomes(64, False)
now = state()
check("unplugged shows", (now["message"], now["plugged"]) == ("battery", False), now["message"])
check("beside the time", 160 < now["width"] < 190 and now["height"] == 32, (now["width"], now["height"]))
picture("unplugged")
settle()
check("then the clock comes back", (message(), state()["width"]) == (None, 84), state()["width"])
becomes(63, False)
check("using it up is not shown", (message(), state()["battery"]) == (None, 63), message())
becomes(63, True)
check("plugged in shows", (message(), state()["plugged"]) == ("battery", True), message())
picture("plugged")
settle()

# One message makes room for another.
becomes(63, False)
(LIGHT / "brightness").write_text("700\n")
time.sleep(0.4)
check("brightness takes over", (message(), state()["width"]) == ("brightness", 280), (message(), state()["width"]))
settle()

# Low.
becomes(20, False)
check("low shows", message() == "battery", message())
picture("low")
time.sleep(1.2)
check("and stays longer", message() == "battery", message())
settle()
becomes(19, False)
check("it is said once", message() is None, message())
click(MIDDLE, TOP + 16)
time.sleep(0.6)
check("the answer to the function", island("battery") == "19", island("battery"))
time.sleep(0.4)
check("the open panel shows it too", message() == "battery" and state()["open"] == 1, state()["open"])
if PICTURES:
    run("grim", "-s", "2", "-g", "440,0 560x460", f"{PICTURES}/panel.png")
island("close")
point(200, 600)
settle()
island("battery")
time.sleep(0.4)
click(MIDDLE, TOP + 16)
time.sleep(0.6)
check("a click on it opens the panel", state()["open"] > 0.9, state()["open"])
island("close")
point(200, 600)
settle()

# Over a fullscreen window only the last warning.
window = start_window()
time.sleep(1)
run("umbriel", "msg", "window-toggle-fullscreen")
time.sleep(0.8)
becomes(19, True)
check("the charger stays hidden there", state()["hidden"] and message() == "battery", message())
settle()
becomes(18, False)
check("so does low", state()["hidden"] and message() == "battery", message())
settle()
becomes(5, False)
check("nearly empty does not", not state()["hidden"] and message() == "battery", message())
settle()
check("and then it hides again", state()["hidden"])
window.terminate()
time.sleep(0.6)

# Settings.
settings(SHORT + 'style = "card"\n')
becomes(40, True)
check("as a card below the clock", state()["height"] > 60 and state()["width"] > 200, state()["height"])
picture("card")
settle()
settings("[messages]\nbattery = false\n")
becomes(4, False)
check("switched off, it is quiet", message() is None and state()["battery"] == 4, message())
settings("[messages]\nlow = []\n")
becomes(3, True)
settle()
becomes(3, False)
settle()
becomes(2, False)
check("no levels, no warnings", message() is None, message())

SETTINGS.unlink()
becomes(80, True)
settle()
used, frames = processor_time(process), state()["drawn"]
time.sleep(3)
check("nothing happens at rest", processor_time(process) - used <= 10 and state()["drawn"] - frames <= 1)

drawn = state()["drawn"]
time.sleep(max(0, 60 - time.time() % 60) + 0.3)
check("a new minute is drawn once", state()["drawn"] - drawn == 1, state()["drawn"] - drawn)
print("    memory", memory(process), "MB, late", state()["late"])
check("small", memory(process) < 12, memory(process))
island("quit")
process.wait(3)

# A session that starts on a battery that is already low.
SETTINGS.write_text(SHORT)
power(12, False)
process = start_island(ISLAND_POWER=str(POWER))
check("low from the start is said", message() == "battery", message())
island("quit")
process.wait(3)
finish()
