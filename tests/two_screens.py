"""Two screens: the island is on the one in use.

    tests/run python3 tests/two_screens.py target/release/island [FOLDER FOR PICTURES]
"""
from helpers import *
from sender import Sender

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
FIRST, SECOND = "HEADLESS-1", "second"
SETTINGS = os.environ["XDG_CONFIG_HOME"] + "/island/config.toml"


def other_screen():
    run("umbriel", "msg", "output-focus-next")


def in_use():
    return next(s["name"] for s in json.loads(run("umbriel", "outputs", "--json")) if s["focused"])


def use(name):
    if in_use() != name:
        other_screen()


def until(true, seconds=3):
    end = time.time() + seconds
    while time.time() < end:
        if true():
            return True
        time.sleep(0.02)
    return False


def rests_on(name):
    now = state()
    return now["screen"] == name and abs(now["x"] - 960) < 1 and abs(now["y"] - 6) < 1


def screens_during(seconds):
    """Every screen it was on in this time."""
    seen, end = [], time.time() + seconds
    while time.time() < end:
        now = state()["screen"]
        if seen[-1:] != [now]:
            seen.append(now)
        time.sleep(0.02)
    return seen


def is_seen(name):
    """The clock's figures are really on this screen, at the top in the middle."""
    picture = subprocess.run(["grim", "-o", name, "-t", "ppm", "-"], capture_output=True).stdout
    start = len(b"\n".join(picture.split(b"\n", 3)[:3])) + 1
    return max(max(picture[start + (y * 1920 + 920) * 3:][:240]) for y in range(8, 36)) > 200


def settings(text):
    os.makedirs(os.path.dirname(SETTINGS), exist_ok=True)
    with open(SETTINGS, "w") as f:
        f.write(text)
    time.sleep(0.3)


start_bus()
os.environ["XDG_DATA_HOME"] = own_programs()
keyboard = start_keyboard()
run("umbriel", "config", "set", f"output.{FIRST}.scale", "1.0")
run("umbriel", "output-create", SECOND, "1920x1080@60")
time.sleep(0.5)
use(FIRST)
settings("[notifications]\npause = 0\nseconds = 2\n")
process = start_island()
sender = Sender()
island("place", "top")
time.sleep(0.5)
check("it begins on the screen in use", rests_on(FIRST), state()["screen"])

other_screen()
check("on the other screen: it comes along", until(lambda: rests_on(SECOND)), state()["screen"])
use(FIRST)
until(lambda: rests_on(FIRST))
other_screen()
until(lambda: state()["y"] < -33)
gone = time.time()
until(lambda: state()["screen"] == SECOND)
check("out of sight, it is there at once", time.time() - gone < 0.1, round(time.time() - gone, 2))
until(lambda: rests_on(SECOND))
check("and is to be seen there", until(lambda: is_seen(SECOND)))
check("and no longer here", not is_seen(FIRST))

seen = []
for _ in range(3):
    other_screen()
    time.sleep(0.05)
    other_screen()
    seen += screens_during(0.4)
check("only passing through: it stays", set(seen) == {SECOND}, seen)
check("in its place", until(lambda: rests_on(SECOND)), state()["y"])

# On its way out already when a key asks for it.
for call in ["open"], ["notifications", "open"], ["page", "sound"]:
    use(SECOND)
    until(lambda: rests_on(SECOND))
    other_screen()
    until(lambda: state()["y"] < 0, 1)
    island(*call)
    time.sleep(0.6)
    now = state()
    good = now["screen"] == FIRST and now["open"] == 1 and abs(now["y"] - 6) < 1
    check(f"halfway out, {' '.join(call)}: all of it is where you are", good, (now["screen"], now["y"]))
    island("page", "programs")
    island("close")
use(SECOND)
until(lambda: rests_on(SECOND))

# A key is pressed before it has come along.
other_screen()
time.sleep(0.03)
island("open")
check("a key opens it where you are", state()["screen"] == FIRST, state()["screen"])
check("at once", until(lambda: state()["open"] > 0.9, 0.6), state()["open"])
time.sleep(0.3)
key("pro")
check("and typing goes there", until(lambda: state()["query"] == "pro", 1), state()["query"])
if PICTURES:
    run("grim", "-o", FIRST, f"{PICTURES}/two-open.png")

other_screen()
end, moved = time.time() + 1.5, []
while time.time() < end:
    now = state()
    if now["open"] > 0.5 and now["screen"] != FIRST:
        moved.append(now["screen"])
    time.sleep(0.02)
check("an open panel never changes screens", not moved, moved)
island("close")
check("closed, it comes along", until(lambda: rests_on(SECOND)), (state()["screen"], in_use()))

other_screen()
time.sleep(0.03)
island("finger", "b", "4")
for step in range(1, 9):
    island("finger", "u", "0", "40", str(step * 0.016))
check("fingers open it where you are", state()["screen"] == FIRST and state()["open"] > 0.5,
      (state()["screen"], state()["open"]))
island("finger", "e", "0", "0.14")
time.sleep(0.4)
island("close")
until(lambda: rests_on(FIRST))

number = sender.send("Hello", "there")
check("a message shows", until(lambda: state()["notifications"]["shown"] == number, 1), state()["notifications"])
other_screen()
seen = screens_during(0.8)
check("it is not torn away while you read", seen == [FIRST], seen)
check("then it comes along", until(lambda: rests_on(SECOND), 4), state()["screen"])

settings(f'[behaviour]\nscreen = "{FIRST}"\n')
check("a screen of its own in the settings: there it goes", until(lambda: rests_on(FIRST)), state()["screen"])
use(SECOND)
check("and stays, whichever is in use", screens_during(0.7) == [FIRST])
run("umbriel", "output-destroy", SECOND)
time.sleep(0.3)
run("umbriel", "output-create", SECOND, "1920x1080@60")
settings(f'[behaviour]\nscreen = "{SECOND}"\n')
check("another one", until(lambda: rests_on(SECOND)), state()["screen"])
run("umbriel", "output-destroy", SECOND)
check("its screen is gone: the one that is left", until(lambda: rests_on(FIRST)), state()["screen"])
run("umbriel", "output-create", SECOND, "1920x1080@60")
check("it is back: so is the island", until(lambda: rests_on(SECOND)), state()["screen"])
settings("")

use(FIRST)
until(lambda: rests_on(FIRST))
window = start_window()
time.sleep(0.8)
island("place", "follow")
use(SECOND)
until(lambda: rests_on(SECOND))
other_screen()
check("it sits on the window over there", until(lambda: state()["screen"] == FIRST and state()["y"] > 10),
      (state()["screen"], state()["y"]))
island("place", "top")
window.kill()
time.sleep(1)

files = lambda: len(os.listdir(f"/proc/{process.pid}/fd"))
sizes = []
for _ in range(16):
    other_screen()
    until(lambda: rests_on(in_use()))
    sizes.append((files(), own_memory(process)))
early, late = ([min(kind) for kind in zip(*part)] for part in (sizes[4:8], sizes[-4:]))
check("nothing is left behind", late[0] <= early[0] and late[1] - early[1] < 0.5,
      (early, late, largest_memory(process)))
time.sleep(1)
drawn = drawn_at_rest(2)
check("nothing is drawn at rest", not drawn, drawn)
settings("[motion]\nreduce = true\n")
other_screen()
until(lambda: state()["screen"] == in_use())
check("without movement it is simply there", rests_on(in_use()), state()["y"])
island("quit")
process.wait(3)
use(FIRST)
settings(f'[behaviour]\nscreen = "{SECOND}"\n')
process = start_island()
island("place", "top")
check("started with a screen of its own", until(lambda: rests_on(SECOND) and is_seen(SECOND)), state()["screen"])
settings('[behaviour]\nscreen = "no such screen"\n')
check("one that does not exist: the one in use", until(lambda: rests_on(FIRST)), state()["screen"])
island("quit")
keyboard.kill()
finish()
