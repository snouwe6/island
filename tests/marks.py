"""The marks beside the time while something listens or watches: always to be seen, also over fullscreen.

    tests/run python3 tests/marks.py target/release/island [FOLDER FOR PICTURES]
"""
import pathlib

from helpers import *
from shares import LINK, NODE, RUNNING, Shares

start_bus()
from sender import *  # noqa: E402  (it needs the bus)

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
BOX = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
SETTINGS = BOX / "config/island/config.toml"
SETTINGS.parent.mkdir(parents=True, exist_ok=True)
CAMERA = BOX / "cameras/video0"
CAMERA.parent.mkdir()
CAMERA.write_text("")
os.environ["ISLAND_CAMERAS"] = str(CAMERA.parent)
ORANGE, GREEN, PURPLE = (255, 159, 10), (48, 209, 88), (191, 90, 242)


def seen(colour_, x, y, width, height):
    """How many points of this piece of the screen are nearly of this colour."""
    picture = subprocess.run(["grim", "-s", "2", "-t", "ppm", "-g", f"{x},{y} {width}x{height}", "-"],
                             capture_output=True).stdout
    dots = picture[-width * height * 12:]
    return sum(all(abs(dots[i + n] - colour_[n]) < 45 for n in range(3)) for i in range(0, len(dots), 3))


def marks(top=6, height=34, left=560, width=320):
    """The colours on the closed island at the top."""
    return [name for name, c in (("orange", ORANGE), ("green", GREEN), ("purple", PURPLE))
            if seen(c, left, top, width, height) > 8]


def settle(seconds=4):
    """Until the island draws no more."""
    end, before = time.time() + seconds, -1
    while time.time() < end and (now := state()["drawn"]) != before:
        before = now
        time.sleep(0.15)


def until(what, seconds=3):
    end = time.time() + seconds
    while not (good := what()) and time.time() < end:
        time.sleep(0.05)
    return good


def uses(*kinds):
    good = until(lambda: state()["watched"] == list(kinds))
    settle()
    return good


def picture(name, area):
    if PICTURES:
        run("grim", "-s", "3", "-g", area, f"{PICTURES}/marks-{name}.png")


CLOSED = "560,0 320x60"
server = start_sound()
run("pactl", "load-module", "module-pipe-source", "source_name=microphone", f"file={BOX}/voice")
shares = Shares()
process = start_island()
keyboard = start_keyboard()
island("place", "top")
point(200, 700)
settle()
narrow = state()["width"]
check("nothing in use, nothing to see", marks() == [], marks())

window = subprocess.Popen(["alacritty", "--config-file", "/dev/null", "-e", "sh", "-c", f"exec sleep 90 < '{CAMERA}'"],
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
check("a camera in use", uses("camera"), state()["watched"])
check("shows a green mark", marks() == ["green"], marks())
one = state()["width"]
check("and the island makes room for it", narrow + 15 < one < narrow + 30, (narrow, one))
picture("camera", CLOSED)
voice = subprocess.Popen(["parec", "--client-name=Meeting", "--device=microphone"], stdout=subprocess.DEVNULL)
uses("microphone", "camera")
check("a microphone gets a mark of its own", marks() == ["orange", "green"], marks())
shares.add(1, NODE, node_name="screen", media_class="Video/Source")
shares.add(2, NODE, node_name="call", media_class="Stream/Input/Video", application_name="A browser with a very long name")
shares.add(3, LINK, link_output_node="1", link_input_node="2")
shares.set(2, RUNNING)
uses("microphone", "camera", "screen")
check("and so does the screen", marks() == ["orange", "green", "purple"], marks())
picture("all", CLOSED)

island("volume", "30")
time.sleep(0.5)
check("the volume does not cover them", state()["message"] == "volume" and marks() == ["orange", "green", "purple"], marks())
picture("volume", CLOSED)
until(lambda: state()["message"] is None)
settle()

point(200, 700)
sender = Sender("Post")
sender.send("Lunch", "The soup is ready", urgency=urgency(2))
check("a notification does not cover them", until(lambda: state()["notifications"]["shown"]) and
      settle() is None and marks(6, 60, 440, 560) == ["orange", "green", "purple"], marks(6, 60, 440, 560))
picture("notification", "480,0 480x120")
island("notifications", "close")
settle()

player = StandIn("standin")
player.say(status="Playing", title="A Song", artist="Somebody", length=200, position=60)
until(lambda: state()["bars"])
time.sleep(1)
check("neither does music", marks() == ["orange", "green", "purple"], (marks(), state()["bars"]))
picture("music", CLOSED)
player.quit()
until(lambda: not state()["music"])
settle()

start = processor_time(process)
frames = state()["drawn"]
time.sleep(2)
check("at rest nothing is drawn", state()["drawn"] - frames <= 1 and processor_time(process) - start <= 20)

# Over a fullscreen window: only the marks.
run("umbriel", "msg", "window-toggle-fullscreen")
time.sleep(0.8)
check("over fullscreen the clock is gone, but not the marks",
      state()["hidden"] and marks(0, 40) == ["orange", "green", "purple"], (state()["hidden"], marks(0, 40)))
picture("fullscreen", CLOSED)
click(720, 14)
time.sleep(0.3)
check("and they are not in the way of a click", state()["open"] == 0)
voice.kill()
uses("camera", "screen")
check("they come and go there too", marks(0, 40) == ["green", "purple"], marks(0, 40))
point(200, 700)
run("umbriel", "msg", "window-toggle-fullscreen")
time.sleep(0.8)

# On the panel: with names, and a click goes there.
other = start_window()
time.sleep(1)
voice = subprocess.Popen(["parec", "--client-name=Meeting", "--device=microphone"], stdout=subprocess.DEVNULL)
uses("microphone", "camera", "screen")
point(720, 400)
island("open")
settle()
ROW = 6 + 72
on_panel = [seen(c, 460 + 20 + n * 155, ROW - 10, 30, 20) > 8 for n, c in enumerate((ORANGE, GREEN, PURPLE))]
check("the panel shows them side by side", on_panel == [True] * 3, on_panel)
# The time makes room: some black between its figures and the names.
gap = [colour(460 + x, 6 + 59) for x in range(30, 130, 2)]
check("the names have room under the time", all(max(c) < 40 for c in gap), max(gap))
picture("panel", "440,0 560x470")
island("volume", "40")
time.sleep(0.5)
check("the volume does not cover them there either", seen(ORANGE, 480, ROW - 10, 30, 20) > 8)
until(lambda: state()["message"] is None)
before = run("umbriel", "focused-window")
click(460 + 28 + 155 + 40, ROW)
check("a click on the camera's name closes the panel", until(lambda: state()["open"] < 0.01))
time.sleep(0.3)
after = run("umbriel", "focused-window", "--json")
check("and goes to the window it is used in", str(window.pid) in after, after)
point(720, 400)
island("open")
settle()
for words in (("d", 460 + 28 + 155 + 40, ROW, 0.01), ("u", 0.05)):
    island("touch", *map(str, words))
check("a finger does the same", until(lambda: state()["open"] < 0.01))
settle()
point(720, 400)
island("open")
settle()
click(460 + 28 + 40, ROW)
settle()
check("without a window it says so", "Meeting" in (state()["trouble"] or ""), state()["trouble"])
island("close")
settle()
check("a function does the same", island("watched", "go", "Meeting").startswith("error") and
      island("watched", "go", "sleep") == "ok", island("watched", "go", "sleep"))

SETTINGS.write_text('[watched]\ncamera = false\nignore = ["meeting"]\n')
check("every kind can be left out, and every program", uses("screen"), state()["watched"])
SETTINGS.write_text("")
check("and come back", uses("microphone", "camera", "screen"), state()["watched"])
for p in (voice, window, other):
    p.kill()
shares.stop()
check("the last one takes its room along", uses() and until(lambda: state()["width"] == narrow), state()["width"])
check("and its colour", marks() == [], marks())
process.terminate()
finish()
