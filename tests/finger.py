"""A finger on the touchscreen: tap, pull, push, the list, bars and songs.

    tests/run python3 tests/finger.py target/release/island [FOLDER FOR PICTURES]

No tool can touch a hidden screen, so the function `touch` hands the island what a finger would do.
"""
from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
MIDDLE, TOP = 720, 6
clock = [0.0]


def touch(what, *at):
    clock[0] += 0.016
    island("touch", what, *(str(n) for n in at), f"{clock[0]:.3f}")


def picture(name):
    if PICTURES:
        run("grim", "-s", "2", "-g", "440,0 560x480", f"{PICTURES}/{name}.png")


def tap(x, y):
    touch("d", x, y)
    touch("m", x + 3, y + 4)  # never quite still
    touch("u")
    time.sleep(0.12)


def drag(start, by, steps=12, lift=True):
    touch("d", *start)
    for n in range(1, steps + 1):
        touch("m", start[0] + by[0] * n / steps, start[1] + by[1] * n / steps)
    if lift:
        touch("u")


start_bus()
start_sound()
player = StandIn("standin")
keyboard = start_keyboard()
process = start_island(XDG_DATA_HOME=own_programs(), XDG_DATA_DIRS="/nowhere")
island("place", "top")
time.sleep(1)

tap(MIDDLE, TOP + 16)
time.sleep(0.6)
check("a tap opens it", state()["open"] == 1, state()["open"])
touch("d", MIDDLE, TOP + 146 + 40 * 2 + 20)
time.sleep(0.1)
check("the program under the finger is chosen", state()["chosen"] == 2 and state()["open"] == 1, state()["chosen"])
touch("m", MIDDLE + 200, TOP + 146 + 40 * 2 + 20)
touch("u")
time.sleep(0.4)
check("slide away, and nothing starts", state()["open"] == 1)
first = lambda: state()["found"][0]
drag((MIDDLE, TOP + 146 + 180), (0, -120), steps=30, lift=False)
check("the list goes along with the finger", first() == "Program 03" and state()["chosen"] == 4, (first(), state()["chosen"]))
seen = colour(MIDDLE - 260 + 16 + 20, TOP + 88 + 40)
check("the row that leaves goes under the search field", max(seen) - min(seen) < 6, seen)
picture("list")
touch("m", MIDDLE, TOP + 146 + 60)
clock[0] += 0.3  # it rests before it lifts
touch("u")
time.sleep(0.5)
check("and stays there", first() == "Program 03" and state()["open"] == 1, first())
drag((MIDDLE, TOP + 146 + 180), (0, -120), steps=5)
time.sleep(0.9)
far = first()
check("a flick carries it further", int(far[-2:]) > 7, far)
drag((MIDDLE, TOP + 146 + 180), (0, -160), steps=3)
time.sleep(0.03)
touch("d", MIDDLE, TOP + 146 + 60)
touch("u")
time.sleep(0.5)
check("a finger stops it, and starts nothing", state()["open"] == 1)
for _ in range(4):
    drag((MIDDLE, TOP + 146 + 20), (0, 200), steps=3)
time.sleep(0.8)
check("the start is the end of it", first() == "Alacritty", first())
drag((MIDDLE, TOP + 60), (0, -150), lift=False)
half = state()["open"]
check("pushed up, it follows", 0.3 < half < 0.7, half)
touch("c")
time.sleep(0.6)
check("a finger taken away changes nothing", state()["open"] == 1, state()["open"])
drag((MIDDLE, TOP + 60), (0, -220))
time.sleep(0.6)
check("pushed further, it closes", state()["open"] == 0, state()["open"])
drag((MIDDLE, TOP + 16), (0, 150), lift=False)
half = state()["open"]
check("pulled down, it follows", 0.3 < half < 0.7, half)
touch("c")
time.sleep(0.6)
check("taken away, it goes back", state()["open"] == 0)
drag((MIDDLE, TOP + 16), (0, 70), steps=3)
time.sleep(0.6)
check("a flick opens it", state()["open"] == 1, state()["open"])
tap(MIDDLE, TOP + 146 + 20)
time.sleep(0.6)
check("a tap starts the program", state()["open"] == 0, state()["trouble"])

island("volume", "50")
time.sleep(0.6)
drag((MIDDLE, TOP + 16), (60, 0))
time.sleep(0.2)
level = state()["volume"]
check("a finger drags the volume", level > 65 and state()["open"] == 0, level)
time.sleep(2)

player.say(status="Playing", title="A Song", artist="Somebody", length=200, position=60)
time.sleep(0.7)
player.told()
drag((MIDDLE, TOP + 16), (-90, 0))
time.sleep(0.3)
check("sideways is the next song", player.told() == ["Next"])
tap(MIDDLE, TOP + 16)
time.sleep(0.7)
player.told()
tap(*map(int, tab("sound")))
time.sleep(0.4)
bar = TOP + 146 + 58
drag((MIDDLE, bar), (40, 0), lift=False)
check("the song is told only on lifting", player.told() == [])
touch("u")
time.sleep(0.3)
told = player.told()
check("then it jumps", len(told) == 1 and told[0].startswith("SetPosition"), told)
drag((MIDDLE, bar), (40, 0), lift=False)
touch("c")
time.sleep(0.3)
check("not when the finger was taken away", player.told() == [])
for odd in ("", "d", "d 1", "d x y z", "m 5 5 nan", "u", "c", "q 1 2 3"):
    island("touch", *odd.split())
check("nonsense does no harm", state()["open"] == 1)
island("quit")
finish()
