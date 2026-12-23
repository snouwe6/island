"""Volume and brightness: the clock stretches into a bar, whoever changes them.

    tests/run python3 tests/levels.py target/release/island [FOLDER FOR PICTURES]

The sound server and the backlight are the test's own. The real ones are never touched.
"""
import pathlib
import re

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
BOX = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
LIGHT = BOX / "light"
SETTINGS = BOX / "config/island/config.toml"
MIDDLE, TOP = 720, 6


def picture(name):
    if PICTURES:
        run("grim", "-s", "3", "-g", "520,0 400x110", f"{PICTURES}/{name}.png")


def volume(sink="@DEFAULT_SINK@"):
    """What the sound server itself says, for every channel."""
    return [int(n) for n in re.findall(r"(\d+)%", run("pactl", "get-sink-volume", sink))]


def muted():
    return "yes" in run("pactl", "get-sink-mute", "@DEFAULT_SINK@")


def message():
    return state().get("message")


def light():
    return int((LIGHT / "brightness").read_text())


def settle():
    """Wait until the bar is gone."""
    time.sleep(2.1)


LIGHT.mkdir()
(LIGHT / "max_brightness").write_text("1000\n")
(LIGHT / "brightness").write_text("500\n")
(LIGHT / "actual_brightness").write_text("500\n")
sound = start_sound()
run("pactl", "set-default-sink", "speaker")
run("pactl", "set-sink-volume", "speaker", "40%")
process = start_island(ISLAND_BACKLIGHT=str(LIGHT))

check("starting shows nothing", message() is None, message())
check("it knows both", (state().get("volume"), state().get("brightness")) == (40, 50), state())

# Somebody else changes it. Just after the start an output may still get its own volume back.
time.sleep(1.2)
run("pactl", "set-sink-volume", "speaker", "55%")
time.sleep(0.4)
check("a change from outside shows", message() == "volume" and state()["volume"] == 55, message())
check("and stretches the clock", state().get("width", 0) > 250, state().get("width"))
picture("volume")
settle()
check("then the clock comes back", message() is None and state().get("width") == 84, state().get("width"))
run("pactl", "set-sink-volume", "headphones", "90%")
time.sleep(0.3)
check("an output not in use stays quiet", message() is None, message())

# Our own functions.
island("volume", "up")
time.sleep(0.3)
check("up is a step", volume() == [60, 60], volume())
island("volume", "down", "1")
time.sleep(0.2)
check("a step can be smaller", volume() == [59, 59], volume())
island("volume", "mute")
time.sleep(0.2)
check("mute", muted() and message() == "volume")
picture("muted")
island("volume", "up")
time.sleep(0.2)
check("louder also ends the silence", not muted())
island("volume", "100")
island("volume", "up")
time.sleep(0.2)
check("never above 100 by itself", volume() == [100, 100], volume())
run("pactl", "set-sink-volume", "speaker", "60%", "30%")
time.sleep(0.2)
island("volume", "40")
time.sleep(0.2)
check("left and right keep their balance", volume() == [40, 20], volume())
for _ in range(40):
    island("volume", "down", "1")
time.sleep(0.2)
check("a held key ends at the right place", volume()[0] == 0, volume())
check("nonsense is refused", "error" in island("volume", "loud") and "error" in island("volume", "nan"))
settle()

# Another output: its volume is known, but nobody changed anything.
run("pactl", "set-default-sink", "headphones")
time.sleep(0.4)
check("another output is no change", (state()["volume"], message()) == (90, None), (state()["volume"], message()))

# Brightness.
(LIGHT / "brightness").write_text("700\n")
time.sleep(0.3)
check("brightness from outside shows", (message(), state()["brightness"]) == ("brightness", 70), state())
picture("brightness")
island("brightness", "up")
time.sleep(0.2)
check("brightness up", light() == 750, light())
island("brightness", "0")
time.sleep(0.2)
check("the screen never goes black", light() == 10, light())
island("brightness", "50")
island("volume", "50")
time.sleep(0.2)
check("the newest one is shown", message() == "volume", message())

# Fingers and pointer.
time.sleep(0.3)
half = state()["width"] / 2
point(MIDDLE, TOP + 16)
time.sleep(1)
run("wlrctl", "pointer", "move", "3", "0")
time.sleep(1)
check("it stays while the pointer is busy with it", message() == "volume", message())
click(MIDDLE - half + 20, TOP + 16)
time.sleep(0.2)
check("the symbol mutes", muted())
click(MIDDLE - half + 20, TOP + 16)
click(MIDDLE, TOP + 16)
time.sleep(0.2)
middle = volume()[0]
check("a click on the bar goes there", 45 < middle < 60, middle)
check("and does not open the panel", state()["open"] == 0)
scroll(20, 3)
time.sleep(0.3)
check("two fingers up is louder", volume()[0] > middle + 5, (middle, volume()))
point(200, 600)
settle()
check("gone after the pointer left", message() is None, message())
click(MIDDLE, TOP + 16)
time.sleep(0.5)
check("a click on the clock still opens the panel", state()["open"] > 0.9)

# On the open panel.
island("volume", "30")
time.sleep(0.3)
check("the open panel shows it too", message() == "volume" and state()["open"] == 1)
if PICTURES:
    run("grim", "-s", "2", "-g", "440,0 560x460", f"{PICTURES}/panel.png")
island("close")
settle()

# Over a fullscreen window, with the pointer out of the way.
point(200, 600)
window = start_window()
time.sleep(1)
run("umbriel", "msg", "window-toggle-fullscreen")
time.sleep(0.8)
check("a fullscreen window hides the clock", state()["hidden"])
run("pactl", "set-sink-volume", "@DEFAULT_SINK@", "33%")
time.sleep(0.3)
check("and what others change", state()["hidden"] and state()["volume"] == 33)
island("volume", "up")
time.sleep(0.3)
check("but not what you ask for", not state()["hidden"] and state()["y"] == TOP)
leaving, until = [], time.time() + 4
while time.time() < until:
    now = state()
    if now["message"] is None:
        leaving.append((now["width"], now["hidden"]))
        if now["hidden"]:
            break
check("it shrinks away before it hides", leaving[-1] == (84, True), leaving[-1])
window.terminate()
time.sleep(0.6)

# The sound server goes and comes back.
sound.terminate()
sound.wait()
time.sleep(0.4)
check("no sound server is no trouble", "error" in island("volume", "up") and state().get("volume") is None)
sound = start_sound()
run("pactl", "set-default-sink", "speaker")
time.sleep(2.5)
run("pactl", "set-sink-volume", "speaker", "35%")
time.sleep(0.3)
check("it hears the new server", state()["volume"] == 35, state()["volume"])

# Settings.
SETTINGS.parent.mkdir(parents=True, exist_ok=True)
SETTINGS.write_text('[messages]\nstyle = "card"\nseconds = 1\n')
time.sleep(0.4)
island("volume", "45")
time.sleep(0.4)
check("as a card below the clock", state()["width"] > 200 and state().get("height", 0) > 60, state().get("height"))
picture("card")
SETTINGS.write_text("[messages]\nvolume = false\n")
time.sleep(1.5)
island("volume", "65")
time.sleep(0.3)
check("switched off, it works without showing", volume()[0] == 65 and message() is None, (volume(), message()))
SETTINGS.unlink()
settle()

used, frames = processor_time(process), state()["frames"]
time.sleep(3)
check("nothing happens at rest", processor_time(process) - used <= 10 and state()["frames"] - frames <= 1)
print("    memory", memory(process), "MB, late", state()["late"])
check("small", memory(process) < 12, memory(process))
island("quit")
process.wait(3)
sound.terminate()
finish()
