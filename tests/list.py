"""The list of notifications in the panel: the bell, the dot, Do not disturb, opening and putting away.

    tests/run python3 tests/list.py target/release/island [FOLDER FOR PICTURES]
"""
import pathlib

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
LEFT, TOP = 720 - 260, 6
BELL, DOT = (int(tab("messages")[0]), int(tab("messages")[1]) - 8), (720 - 42 + 75, TOP + 16)
ROW = lambda n: (LEFT + 150, TOP + 146 + 40 * n + 18)
start_bus()
from sender import *  # noqa: E402  (it needs the bus)

SETTINGS = pathlib.Path(os.environ["XDG_RUNTIME_DIR"]) / "config/island/config.toml"
finger_time = [0.0]


def settings(**changes):
    words = {"seconds": 1, "pause": 0, **changes}
    SETTINGS.write_text("[notifications]\n" + "".join(f"{k} = {json.dumps(v)}\n" for k, v in words.items()))
    time.sleep(0.4)


def now():
    return state()["notifications"]


def picture(name):
    if PICTURES:
        time.sleep(0.35)
        run("grim", "-s", "2", "-g", "440,0 560x460", f"{PICTURES}/list-{name}.png")


def finger(what, *at):
    finger_time[0] += 0.016
    island("touch", what, *(str(n) for n in at), f"{finger_time[0]:.3f}")


def drag(start, by, lift=True):
    finger("d", *start)
    for n in range(1, 11):
        finger("m", start[0] + by[0] * n / 10, start[1] + by[1] * n / 10)
    if lift:
        finger("u")


def bright(place):
    return max(colour(*place)) > 60


def window(kind):
    process = subprocess.Popen(
        ["alacritty", "--config-file", "/dev/null", "--class", kind, "-e", "sleep", "90"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    atexit.register(process.kill)
    for _ in range(60):
        for w in json.loads(run("umbriel", "windows", "--json")):
            if kind in w.values():
                time.sleep(0.2)
                return w["id"]
        time.sleep(0.05)
    sys.exit(f"no window {kind}")


def in_use():
    windows = json.loads(run("umbriel", "windows", "--json"))
    return next((w["id"] for w in windows if w["focused"] and w["visible"]), None)


def leave():
    island("close")
    time.sleep(0.5)


SETTINGS.parent.mkdir(parents=True, exist_ok=True)
settings()
process = start_island(XDG_DATA_HOME=own_programs(), XDG_DATA_DIRS="/nowhere")
keyboard = start_keyboard()
island("place", "top")
point(200, 700)
a = Sender("Messenger")

# Nothing there yet.
check("at rest there is no dot", not bright(DOT), colour(*DOT))
island("open")
time.sleep(0.5)
check("the bell is in the panel", any(bright((BELL[0] + x, BELL[1])) for x in (-4, 0, 4)), colour(*BELL))
click(*BELL)
time.sleep(0.4)
check("it opens the list", state()["page"] == "messages" and state()["open"] == 1, state()["page"])
check("which says there is nothing", state()["found"] == ["Do not disturb", "No messages"], state()["found"])
picture("empty")
click(*tab("programs"))
time.sleep(0.3)
check("the first tab is the way back", state()["page"] == "programs", state()["page"])
point(200, 700)
leave()

# What came.
ada = a.send("Ada", "Lunch at one?", icon="own3")
time.sleep(2)
check("what was shown leaves no dot", now()["shown"] is None and not bright(DOT), (now(), colour(*DOT)))
settings(muted=["Radio"])
radio = Sender("Radio").send("Now playing", "Something")
time.sleep(0.3)
check("what you never want to see leaves none either", not bright(DOT))
island("open")
time.sleep(0.4)
bob = a.send("Bob", "The report is ready and waits for you in the usual place, have a look when you can", icon="own5",
             actions=["default", "Open"])
leave()
check("what came unseen leaves a dot", bright(DOT), colour(*DOT))
if PICTURES:
    run("grim", "-s", "4", "-g", "640,0 160x44", f"{PICTURES}/list-dot.png")
island("open")
time.sleep(0.4)
key("-M", "ctrl", "-k", "m")
time.sleep(0.4)
s = state()
check("Ctrl+M opens it, the newest first", s["found"] == ["Do not disturb", "Bob", "Now playing", "Ada"], s["found"])
check("and begins there", s["chosen"] == 1, s["chosen"])
picture("three")
check("now all are seen", now()["new"] == 0, now())
key("lunch")
check("what they say is searched too", state()["found"] == ["Ada"], state()["found"])
key("-k", "Escape")
grace = a.send("Grace", "", icon="own7")
time.sleep(0.2)
s = state()
check("a new one appears in the open list", s["found"][1] == "Grace" and now()["new"] == 0, s["found"])
check("the chosen one stays chosen", s["found"][s["chosen"]] == "Bob", (s["found"], s["chosen"]))
leave()
check("no dot afterwards", not bright(DOT))

# Opening one.
notes = window("org.own.Notes")
window("something.else")
b = Sender("org.own.Notes")
b.send("A note", "", actions=["default", "Open"])
time.sleep(1.8)
b.heard.clear()
island("notifications", "open")
time.sleep(0.5)
s = state()
check("the function opens it", s["page"] == "messages" and s["open"] > 0.99, (s["page"], s["open"], s["keyboard"]))
key("-k", "Return")
time.sleep(0.6)
check("Enter tells the program", any(h[0] == "ActionInvoked" for h in b.heard), b.heard)
check("goes to its window, and closes", in_use() == notes and state()["open"] == 0, (in_use(), notes))
question = b.send("Really?", "", actions=["yes", "Yes", "no", "No"], expire=0)
time.sleep(0.6)
island("notifications", "open")
time.sleep(0.5)
key("-k", "Return")
time.sleep(0.7)
check("one with buttons comes back out", now()["shown"] == question and state()["open"] == 0, now())
island("notifications", "press", str(question), "yes")
time.sleep(0.6)

# Putting away.
island("notifications", "open")
time.sleep(0.5)
a.heard.clear()
check("they are there", state()["found"][1:3] == ["Grace", "Bob"], state()["found"])
key("-k", "Delete")
check("Delete puts one away", grace not in now()["kept"] and a.heard == [("NotificationClosed", grace, 2)], a.heard)
drag(ROW(1), (30, 0), lift=False)
picture("slide")
finger("u")
time.sleep(0.1)
check("a short slide does nothing", bob in now()["kept"] and state()["open"] == 1)
drag(ROW(1), (150, 5))
time.sleep(0.2)
check("a finger slides one away", bob not in now()["kept"] and state()["open"] == 1, now())
drag(ROW(0), (150, 5))
check("but not the switch", state()["found"][0] == "Do not disturb")
point(*ROW(1))
scroll(5, 20, sideways=True)
time.sleep(0.2)
check("so do two fingers", radio not in now()["kept"], now())
point(*ROW(1))
run("wlrctl", "pointer", "click", "right")
time.sleep(0.15)
check("and the right button", now()["kept"] == [], now())
for n in range(12):
    a.send(f"Number {n:02}", "")
time.sleep(0.3)
point(*ROW(1))
scroll(4, 40)
time.sleep(0.4)
check("the list scrolls", state()["chosen"] > 3 and len(now()["kept"]) == 12, state()["chosen"])
picture("many")
click(LEFT + 520 - 50, TOP + 111)
time.sleep(0.2)
check("Clear all", now()["kept"] == [] and state()["found"] == ["Do not disturb", "No messages"], state()["found"])
point(720, TOP + 60)  # still on the panel: the window beside it would take the keyboard

# Do not disturb.
key("-k", "Return")
s = state()
check("for an hour", now()["quiet"] == "hour", (s["open"], s["page"], s["chosen"], s["keyboard"], s["found"]))
key("-k", "Return")
check("until you say so", now()["quiet"] == "on", now()["quiet"])
picture("quiet")
point(200, 700)
leave()
mute = a.send("Psst", "")
time.sleep(0.5)
check("nothing shows, and no dot nags", now()["shown"] is None and mute in now()["kept"] and not bright(DOT), now())
alarm = a.send("Fire", "", urgency=urgency(2))
time.sleep(0.6)
check("what is urgent does", now()["shown"] == alarm, now())
island("notifications", "clear")
island("quit")
process.wait(3)
process = start_island(XDG_DATA_HOME=os.environ["XDG_RUNTIME_DIR"] + "/programs", XDG_DATA_DIRS="/nowhere")
check("it is remembered", now()["quiet"] == "on", now()["quiet"])
check("the function turns it off", island("notifications", "quiet", "off") == "ok" and now()["quiet"] == "off")
island("notifications", "quiet", "0.01")  # minutes
check("or on for a while", now()["quiet"] == "hour", now()["quiet"])
time.sleep(1.2)
check("which ends by itself", now()["quiet"] == "off", now()["quiet"])

# Pulled out of a message.
island("place", "top")
settings(seconds=20)
late = a.send("Pull me", "")
time.sleep(0.8)
drag((720, TOP + 25), (0, 220))
time.sleep(0.6)
check("a message pulled down opens the list", state()["page"] == "messages" and state()["open"] == 1, state()["page"])
leave()
settings(dot=False)
island("open")
time.sleep(0.4)
a.send("Unseen", "")
leave()
check("the dot can be switched off", not bright(DOT))
finish()
