"""What plays, on every tab: beside the clock of the open panel, and nothing moves for it.

    tests/run python3 tests/playing.py target/release/island [FOLDER FOR PICTURES]

The player, the sound and the cover are the test's own.
"""
import pathlib

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
BOX = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
SETTINGS = BOX / "config/island/config.toml"
os.environ.update(XDG_DATA_HOME=own_programs(12), XDG_DATA_DIRS="/nowhere")
LEFT, TOP, SIZE = 460, 6, (520, 448)
COVER = (LEFT + 200, TOP + 44)  # the circle on the small cover
BUTTON, WORDS = (LEFT + 354, TOP + 47), (LEFT + 260, TOP + 40)
SONG = {"status": "Playing", "title": "A Song With A Rather Long Name For This Place", "artist": "Somebody",
        "length": 200, "position": 60, "cover": f"file://{BOX}/one.png"}


def until(what, seconds=3):
    end = time.time() + seconds
    while not (good := what()) and time.time() < end:
        time.sleep(0.03)
    return good


def picture(name):
    if PICTURES:
        run("grim", "-s", "2", "-g", "440,0 560x480", f"{PICTURES}/playing-{name}.png")


def shown():
    return (state()["music"] or {}).get("shown")


def is_cover(at):
    red, green, blue = colour(*map(int, at))
    return red > 200 and 90 < green < 170 and blue < 100


def rest():
    """The list and the tabs: everything that must not move."""
    return pixels(LEFT + 10, TOP + 84, 500, 350)


def settings(text):
    SETTINGS.write_text(text)
    time.sleep(0.6)


draw_cover(BOX / "one.png", 120)
SETTINGS.parent.mkdir(parents=True, exist_ok=True)
SETTINGS.write_text("")
start_bus()
start_sound()
player = StandIn("standin")
process = start_island()
start_keyboard()
island("place", "top")
point(200, 600)
island("open")
until(lambda: state()["open"] > 0.99 and state()["keyboard"])
time.sleep(0.6)
plain = rest()
check("nothing plays, nothing shows", shown() is None and not is_cover(COVER), colour(*COVER))
player.say(**SONG)
time.sleep(0.8)
check("music begins: it is beside the clock", shown() == "small" and is_cover(COVER), (shown(), colour(*COVER)))
check("and nothing else has moved", rest() == plain and (state()["width"], state()["height"]) == SIZE)
picture("programs")

for name, page in [("wifi", "network"), ("bluetooth", "bluetooth"), ("messages", "messages"),
                   ("calendar", "calendar"), ("settings", "settings")]:
    click(*tab(name))
    until(lambda: state()["page"] == page)
    time.sleep(0.5)
    check(f"on the tab {page} too", state()["page"] == page and shown() == "small" and is_cover(COVER), colour(*COVER))
    picture(page)
click(*tab("sound"))
time.sleep(0.6)
check("on Sound only the big one", shown() == "big" and not is_cover(COVER) and is_cover((LEFT + 60, TOP + 180)), colour(*COVER))
picture("sound")
click(*tab("programs"))
time.sleep(0.6)
check("and back again", shown() == "small" and is_cover(COVER))

# The button, the words, the cover.
player.told()
click(*BUTTON)
time.sleep(0.4)
check("the button pauses", player.told() == ["PlayPause"] and not state()["music"]["playing"], state()["music"]["playing"])
check("and the page stays", state()["page"] == "programs", state()["page"])
picture("paused")
check("a paused song stays", until(lambda: shown() == "small") and is_cover(COVER))
click(*BUTTON)
time.sleep(0.8)
check("and plays on", player.told() == ["PlayPause"] and state()["music"]["playing"])
for what, at in [("words", WORDS), ("cover", COVER)]:
    click(*at)
    check(f"the {what} lead to the big player", until(lambda: state()["page"] == "sound") and shown() == "big", state()["page"])
    check("in the open panel", state()["open"] == 1)
    click(*tab("programs"))
    until(lambda: state()["page"] == "programs")
    time.sleep(0.5)

# Two fingers sideways: another song, not another tab.
player.told()
point(*WORDS)
scroll(12, 12, sideways=True)
time.sleep(0.5)
check("sideways is another song", player.told() in (["Next"], ["Previous"]) and state()["page"] == "programs", state()["page"])

# A finger: tap the button, tap the words, slide over them.
def touch(what, *at):
    moment[0] += 0.016
    island("touch", what, *(str(n) for n in at), f"{moment[0]:.3f}")


moment = [0.0]
touch("d", BUTTON[0] + 12, BUTTON[1] + 15)
touch("u")
time.sleep(0.5)
check("a finger near the button pauses", player.told() == ["PlayPause"])
touch("d", *BUTTON)
touch("u")
time.sleep(0.5)
player.told()
touch("d", *WORDS)
for n in range(1, 13):
    touch("m", WORDS[0] - 10 * n, WORDS[1])
touch("u")
time.sleep(0.5)
check("a finger sideways is the next song", player.told() == ["Next"] and state()["page"] == "programs", state()["page"])
touch("d", *WORDS)
touch("u")
check("a tap leads to the big player", until(lambda: state()["page"] == "sound"), state()["page"])
if PICTURES:  # the cover on its way
    time.sleep(0.5)
    for way, name in [("programs", "up"), ("sound", "down")]:
        point(*tab(way))
        taken = [subprocess.Popen(["sh", "-c", f"sleep {0.02 + n * 0.035}; exec grim -s 1 -g '460,0 520x270' "
                                   f"{PICTURES}/playing-{name}-{n}.png"]) for n in range(6)]
        run("wlrctl", "pointer", "click", "left")
        [one.wait() for one in taken]
        time.sleep(0.8)
click(*tab("programs"))
until(lambda: state()["page"] == "programs")

time.sleep(1)
frames, minute = state()["drawn"], time.time() // 60
time.sleep(4)
drawn = state()["drawn"] - frames - (time.time() // 60 != minute)
check("it costs nothing at rest", drawn <= 0, drawn)

# With a timer the artist gives way.
island("timer", "5 min tea")
time.sleep(0.7)
check("a timer leaves the cover alone", shown() == "small" and is_cover(COVER))
picture("timer")
title = lambda: pixels(LEFT + 221, TOP + 30, 110, 15)
point(200, 600)
time.sleep(0.4)
away = title()
point(*WORDS)
time.sleep(0.4)
check("the title does not promise what a click will not do", title() == away)
point(*COVER)
time.sleep(0.4)
check("on the cover it does", title() != away)
click(*WORDS)
time.sleep(0.4)
picture("to-timer")
check("the words lead to the timer", state()["page"] == "programs", state()["page"])
click(*COVER)
check("the cover still to the player", until(lambda: state()["page"] == "sound"), state()["page"])
click(*tab("programs"))
island("timer", "stop")
time.sleep(0.6)

# The volume has the same place for a moment.
island("volume", "+5")
time.sleep(0.5)
check("the volume takes its place", state()["message"] == "volume" and not is_cover(COVER), colour(*COVER))
picture("volume")
check("then it is back", until(lambda: state()["message"] is None and is_cover(COVER), 5), colour(*COVER))

player.say(id=2, title="Two", artist="", cover="", position=0)
time.sleep(0.6)
check("no cover: a note in its place", shown() == "small" and not is_cover(COVER))
picture("note")
player.quit()
time.sleep(0.7)
point(200, 600)
check("it is gone, and nothing has moved", shown() is None and (state()["width"], state()["height"]) == SIZE)
picture("gone")

# Closing: from here the cover goes to the clock.
player = StandIn("again")
player.say(**SONG)
time.sleep(0.5)
island("close")
time.sleep(0.8)
check("closed it is beside the clock", shown() == "clock" and state()["width"] == 136, (shown(), state()["width"]))

# Settings.
settings("[music]\neverywhere = false\n")
island("open")
time.sleep(0.8)
check("switched off", shown() is None and not is_cover(COVER), shown())
click(*tab("sound"))
time.sleep(0.5)
check("the big one is still there", shown() == "big")
settings("[panel]\nheight = 300\n")
check("too low for the big one: the small one stays", shown() == "small" and is_cover(COVER), shown())
settings("[music]\npanel = false\n")
check("no player at all", shown() is None and not is_cover(COVER), shown())
settings("[panel]\nwidth = 420\n")
island("close")
time.sleep(0.6)
island("open")
time.sleep(0.8)
check("a narrow panel: cover and button", shown() == "small", shown())
picture("narrow")
island("timer", "5 min")
time.sleep(0.5)
check("no room for both: the timer goes first", shown() is None, shown())
picture("narrow-timer")
island("timer", "stop")
time.sleep(0.5)
check("and then the song is back", shown() == "small", shown())
settings('[panel]\ntabs = ["programs", "settings"]\n')
island("close")
time.sleep(0.6)
island("open")
time.sleep(0.8)
click(*WORDS)
time.sleep(0.4)
check("without the tab Sound no way there", state()["page"] == "programs", state()["page"])
check("smooth", state()["late"] <= 2, state()["late"])
island("quit")
process.wait(3)
finish()
