"""Timers: typed, seen as a line under the clock, counted on the panel, and said when they are over.

    tests/run python3 tests/timer.py target/release/island [FOLDER FOR PICTURES]
"""
import wave

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
os.environ.update(XDG_DATA_HOME=own_programs(3), XDG_DATA_DIRS="/nowhere")


def until(what, seconds=3):
    end = time.time() + seconds
    while not (good := what()) and time.time() < end:
        time.sleep(0.03)
    return good


def picture(name):
    if PICTURES:
        subprocess.run(["grim", "-g", "400,0 640x460", f"{PICTURES}/timer-{name}.png"])


def look_for(words):
    island("close")
    until(lambda: state()["open"] < 0.01)
    island("open")
    until(lambda: state()["open"] > 0.99 and state()["keyboard"])
    time.sleep(0.2)
    key(words)
    time.sleep(0.2)
    return state()["found"]


def line():
    """How long the line under the resting clock is."""
    width, y = 84, 6 + state()["height"] - 5
    row = pixels(720 - 42, int(y), width, 3)[-width * 9:]
    dots = [row[i:i + 3] for i in range(0, len(row), 3)]
    return max(sum(1 for d in dots[n * width:(n + 1) * width] if max(d) > 90) for n in range(3))


def timers():
    return state()["timers"]


def heard(seconds, meanwhile=None):
    """What comes out of the speakers for so long: when each sound began. Nothing real is ever played."""
    recorder = subprocess.Popen(["timeout", str(seconds), "parec", "--raw", "--device=speaker.monitor", "--rate=8000",
                          "--channels=1", "--format=s16le", "--latency-msec=20"], stdout=subprocess.PIPE)
    if meanwhile:
        time.sleep(1.2)  # it is listening by then
        meanwhile()
    raw = recorder.communicate()[0]
    piece = 8000 // 20
    samples = struct.unpack(f"<{len(raw) // 2}h", raw[:len(raw) // 2 * 2])
    loud = [max(map(abs, samples[n:n + piece])) > 300 for n in range(0, len(samples) - piece, piece)]
    # Half a second of silence, and the next is another one.
    return [n / 20 for n, yes in enumerate(loud) if yes and not any(loud[max(n - 10, 0):n])]


start_bus()
sound = start_sound()
process = start_island()
start_keyboard()
island("place", "top")
point(200, 700)

check("no line without a timer", line() == 0, line())
found = look_for("tea 10 min")
check("typed words are a timer", found[:1] == ["Start 10 min: tea"], found)
picture("typed")
key("-k", "Return")
check("Enter starts it, and the panel closes", until(lambda: timers() and state()["open"] < 0.01), state()["open"])
check("it counts from the full time", 595 < timers()[0]["left"] <= 600, timers())
time.sleep(0.6)
full = line()
picture("line")
check("a line under the clock", full > 30, full)
check("the clock stays as wide as ever", state()["width"] == 84, state()["width"])
used, drawn = processor_time(process), state()["drawn"]
time.sleep(4)
check("a long timer rests", processor_time(process) - used <= 10 and state()["drawn"] - drawn <= 2, state()["drawn"] - drawn)

# A second one, that ends sooner, is the one to see.
island("timer", "8 s")
time.sleep(0.6)
first = line()
time.sleep(3.5)
check("the line gets shorter", 4 < line() < first - 10, (first, line()))
check("both count", len(timers()) == 2, timers())
over = until(lambda: state()["notifications"]["shown"], 6)
check("its end is said", bool(over) and len(timers()) == 1, state()["notifications"])
picture("over")
time.sleep(1)
check("until it is seen", bool(state()["notifications"]["shown"]))
island("notifications", "clear")
time.sleep(0.6)

# On the panel.
island("open")
until(lambda: state()["open"] > 0.99)
picture("open")
time.sleep(1.5)  # it still springs a little
drawn = state()["drawn"]
time.sleep(5)
drawn = state()["drawn"] - drawn
check("open, the seconds count", 5 <= drawn <= 6, drawn)
click(460 + 200, 6 + 47)
time.sleep(0.2)
check("a click on the time left lists it", state()["found"][:2] == ["Pause tea", "Stop tea"], state()["found"])
key("-k", "Return")
time.sleep(0.2)
left = timers()[0]
time.sleep(1.2)
check("a pause holds it", left["paused"] and timers()[0]["left"] == left["left"], (left, timers()))
check("and can be ended", look_for("timer")[:2] == ["Go on with tea", "Stop tea"], state()["found"])
picture("paused")

# A restarted island goes on counting.
island("timer", "resume")
before = timers()[0]["left"]
process.terminate()
process.wait()
process = start_island()
time.sleep(0.5)
check("a new island knows it still", timers() and before - 8 < timers()[0]["left"] < before, (before, timers()))
check("stop by its name", island("timer", "stop tea") == "ok" and timers() == [], timers())
check("nothing to stop is said", island("timer", "stop").startswith("error"))
check("nonsense is no timer", island("timer", "soon").startswith("error"), island("timer", "soon"))
found = look_for("timer")
check("the word alone tells how", found[:1] == ["Timer"], found)
found = look_for("4")
check("a bare number is no timer", "Start 4 min" not in found, found)
settings = os.path.join(os.environ["XDG_CONFIG_HOME"], "island", "config.toml")
os.makedirs(os.path.dirname(settings), exist_ok=True)
with open(settings, "w") as f:
    f.write("[timer]\nline = false\n")
island("close")
island("timer", "10 min")
time.sleep(1)
check("the line can be left out", line() == 0, line())
island("timer", "stop")


# The end can be heard.
def settle(words=""):
    with open(settings, "w") as f:
        f.write(words)
    island("notifications", "clear")
    time.sleep(2.2)


def playing():
    return "island" in run("pactl", "list", "sink-inputs")


def press_the_switch():
    island("notifications", "clear")
    island("page", "settings")
    until(lambda: state()["open"] > 0.99)
    key("timer")
    time.sleep(0.2)
    picture("switch")
    key("-k", "Return")


settle()
heard(1)  # these speakers need a moment to wake up, and what they play meanwhile comes too early
island("timer", "1 s")
rings = heard(8)
check("it rings, again and again until it is seen", len(rings) == 3 and rings[0] < 2.2, rings)
island("notifications", "clear")
check("seen, it stops", until(lambda: not playing(), 2.5) and heard(3) == [], playing())
island("timer", "1 s")
check("nobody comes", until(playing) and until(lambda: not playing(), 20), playing())
check("so it ends by itself, and the message stays", bool(state()["notifications"]["shown"]))
check("nothing is left behind", "chime" not in run("ps", "-T", "-o", "comm=", "-p", str(process.pid)))

settle("[timer]\nsound = false\n")
island("timer", "1 s")
check("or it is quiet", heard(3) == [] and bool(state()["notifications"]["shown"]))

mine = os.environ["XDG_RUNTIME_DIR"] + "/mine.wav"
with wave.open(mine, "wb") as f:
    f.setnchannels(2), f.setsampwidth(2), f.setframerate(22050)
    f.writeframes((struct.pack("<hh", 9000, 9000) * 40 + struct.pack("<hh", -9000, -9000) * 40) * 270)
settle(f'[timer]\nsound = "{mine}"\n')
island("timer", "1 s")
own = heard(3.5)
check("with a sound of your own", len(own) >= 1, own)
settle('[timer]\nsound = "/nowhere.wav"\n')
island("timer", "1 s")
check("a missing one is replaced", len(heard(3)) >= 1)

# One that ended long ago, while the computer slept: the message is enough.
settle()
island("timer", "10 min")
process.terminate()
process.wait()
kept = os.environ["XDG_RUNTIME_DIR"] + "/island-timers.json"
with open(kept) as f:
    old = json.load(f)
entries = old if isinstance(old, list) else next(v for v in old.values() if isinstance(v, list))
entries[0]["ends"] = time.clock_gettime(time.CLOCK_BOOTTIME) - 600
with open(kept, "w") as f:
    json.dump(old, f)
process = start_island()
check("missed by long, it is said without a sound",
      heard(3) == [] and bool(until(lambda: state()["notifications"]["shown"])), state()["notifications"])

# The switch among the settings.
island("timer", "tea 10 min")
press_the_switch()
check("among the settings are no timers", state()["found"] == ["Timer sound"], state()["found"])
click(460 + 200, 6 + 47)
time.sleep(0.3)
check("a click on the time left leads to them from there", state()["found"][:2] == ["Pause tea", "Stop tea"], state()["found"])
island("timer", "stop")
island("close")
island("timer", "1 s")
check("off with one press", heard(3) == [])
rings = heard(7, press_the_switch)
check("on again, it lets you hear it once", len(rings) == 1, rings)
process.terminate()
finish()
