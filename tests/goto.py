"""From the song to the program that plays it: its window, wherever it is, or a way to open one.

    tests/run python3 tests/goto.py target/release/island [FOLDER FOR PICTURES]
"""
import pathlib
import shlex

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
BOX = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
HERE = pathlib.Path(__file__).parent
SONG = {"status": "Playing", "title": "A Song", "artist": "Somebody", "length": 200, "position": 20}
TITLE, PAUSE, BAR = (600, 168), (899, 190), (690, 210)  # on the player


def picture(name):
    if PICTURES:
        run("grim", "-s", "2", "-g", "440,0 560x560", f"{PICTURES}/{name}.png")


def window(kind, title, *command):
    """A window with this app_id and title. Returns its number."""
    before = {w["id"] for w in windows()}
    process = subprocess.Popen(
        ["alacritty", "--config-file", "/dev/null", "--class", kind, "-o", "window.dynamic_title=false",
         "--title", title, "-e", *(command or ("sleep", "90"))],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    atexit.register(process.kill)
    for _ in range(60):
        new = [w["id"] for w in windows() if w["id"] not in before]
        if new:
            time.sleep(0.15)
            return new[0]
        time.sleep(0.05)
    sys.exit(f"no window {kind}")


def windows():
    return json.loads(run("umbriel", "windows", "--json"))


def in_use():
    """The window with the keyboard, or that gets it back when the panel closes."""
    return next((w["id"] for w in windows() if w["focused"] and w["visible"]), None)


def use(number):
    """Umbriel tells about windows every 16 ms at most: two changes at once are one."""
    run("umbriel", "msg", "window-focus", number)
    time.sleep(0.25)


def look():
    island("page", "sound")
    time.sleep(0.6)


def go(at=TITLE):
    """Open the panel, press there, and say which window is in use then."""
    look()
    click(*at)
    time.sleep(0.6)
    return in_use()


start_bus()
os.environ["XDG_DATA_HOME"] = own_programs()
os.environ["XDG_DATA_DIRS"] = "/nothing"
started = BOX / "started"
(pathlib.Path(os.environ["XDG_DATA_HOME"]) / "applications/own.player.desktop").write_text(
    f"[Desktop Entry]\nType=Application\nName=Own Player\nExec=touch {started}\n")
process = start_island()
keyboard = start_keyboard()
island("place", "top")  # it would follow the window in use, and the places above would be wrong

# By the name of its desktop file. Two windows: the one with the song in its title.
one = window("org.own.Browser", "News")
two = window("org.own.Browser", "a song - Tube")
other = window("something", "Notes")
browser = StandIn("firefox.instance_1_7", identity="Mozilla", entry="org.own.browser")
browser.say(**SONG)
check("the state says where it would go", state()["music"]["window"] == two, state()["music"])
check("the window with the song", go() == two, (in_use(), one, two, other))
check("and the island closes", state()["open"] < 0.1, state()["open"])
browser.say(title="Something Else")
use(one)
use(other)
check("no title fits: the one used last", go() == one, (in_use(), one, two, other))
use(other)
go(PAUSE)
told = browser.told()
check("the button stays a button", (in_use() == other, told) == (True, ["PlayPause"]), (in_use(), told))
click(*BAR)
time.sleep(0.4)
check("the bar stays a bar", in_use() == other and state()["open"] > 0.9, state()["open"])
point(*TITLE)
time.sleep(0.3)
picture("goto-hover")
point(720, 300)
time.sleep(0.3)
picture("goto")
island("close")
time.sleep(0.4)

# On another workspace, by its function, and with a finger.
run("umbriel", "msg", "workspace-switch", "--index", "2")
time.sleep(0.5)
check("nothing in use there", in_use() != one, in_use())
check("the function too", island("music", "open") == "ok")
time.sleep(0.6)
check("back on the other workspace", in_use() == one, in_use())
use(other)
look()
island("touch", "d", str(TITLE[0]), str(TITLE[1]), "1")
island("touch", "u", "1.1")
time.sleep(0.6)
check("a tap does the same", in_use() == one, in_use())
browser.quit()

# A player inside a terminal: no name fits, but the terminal is its parent.
pipe = BOX / "pipe"
os.mkfifo(pipe)
play = f"{shlex.quote(sys.executable)} {shlex.quote(str(HERE / 'player.py'))} inside < {shlex.quote(str(pipe))}"
terminal = window("term", "zsh", "sh", "-c", play)
lines = open(pipe, "w")
time.sleep(0.6)
print(json.dumps(SONG), file=lines, flush=True)
use(other)
time.sleep(0.5)
check("a player in a terminal", go() == terminal, (in_use(), terminal, state()["music"]))
lines.close()
time.sleep(0.4)

# No window: ask the program, or start it, or do not pretend.
use(other)
hidden = StandIn("hidden", **{"raise": True})
hidden.say(**SONG)
go()
told = hidden.told()
check("without a window it is asked to show itself", told == ["Raise"], (told, state()["music"]))
hidden.quit()
closed = StandIn("closed", entry="own.player")
closed.say(**SONG)
go()
check("or started", started.exists(), (state()["music"], state()["trouble"]))
closed.quit()
island("quit")
process.wait(3)
started.unlink()
process = start_island()
island("place", "top")
closed = StandIn("closed", entry="own.player")
closed.say(**SONG)
check("also before the panel was ever open", island("music", "open") == "ok")
time.sleep(0.4)
check("and it starts", started.exists())
closed.quit()
lonely = StandIn("lonely")
lonely.say(**SONG)
go()
check("nowhere to go: a click does nothing", state()["open"] > 0.9 and in_use() == other, state()["open"])
check("and the function says so", island("music", "open").startswith("error"), island("music", "open"))
picture("goto-nowhere")

island("quit")
process.wait(3)
finish()
