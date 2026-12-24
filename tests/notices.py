"""Notifications on the island: how they come, wait, look, answer and leave.

    tests/run python3 tests/notices.py target/release/island [FOLDER FOR PICTURES]
"""
import pathlib
import threading

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
MIDDLE, TOP, WIDTH = 720, 6, 360
start_bus()
from sender import *  # noqa: E402  (it needs the bus)

SETTINGS = pathlib.Path(os.environ["XDG_RUNTIME_DIR"]) / "config/island/config.toml"
finger_time = [0.0]


def settings(**changes):
    words = {"seconds": 2, "pause": 0, **changes}
    SETTINGS.write_text("[notifications]\n" + "".join(f"{k} = {json.dumps(v)}\n" for k, v in words.items()))
    time.sleep(0.4)


def now():
    return state()["notifications"]


def shows(number, within=1.0):
    """Is this one on the island, and has it stopped moving, before so many seconds are over?"""
    end, drawn = time.time() + within, None
    while time.time() < end:
        s = state()
        if s["notifications"]["shown"] == number and s["notifications"]["seen"] == 1 and s["drawn"] == drawn:
            return True
        drawn = s["drawn"]
        time.sleep(0.04)  # more than one frame
    return False


def gone(within=1.0):
    end = time.time() + within
    while time.time() < end:
        if now()["seen"] <= 0.01:
            return True
        time.sleep(0.03)
    return False


def picture_of(name):
    if PICTURES:
        run("grim", "-s", "2", "-g", "500,0 440x170", f"{PICTURES}/notice-{name}.png")


def on_card(x, y):
    """A place on the message, from its top left corner. Less than 0: from the right, or from below."""
    height = state()["height"]
    return MIDDLE - WIDTH / 2 + (x if x >= 0 else WIDTH + x), TOP + (y if y >= 0 else height + y)


def away():
    point(200, 700)


def finger(what, *at):
    finger_time[0] += 0.016
    island("touch", what, *(str(n) for n in at), f"{finger_time[0]:.3f}")


def drag(by, lift=True):
    x, y = on_card(150, 25)
    finger("d", x, y)
    for n in range(1, 11):
        finger("m", x + by[0] * n / 10, y + by[1] * n / 10)
    if lift:
        finger("u")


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


SETTINGS.parent.mkdir(parents=True, exist_ok=True)
settings()
start_sound()
process = start_island(XDG_DATA_HOME=own_programs(), XDG_DATA_DIRS="/nowhere")
keyboard = start_keyboard()
island("place", "top")
away()
a = Sender("Messenger")
clock_size = (state()["width"], state()["height"])

# It grows out of the clock, and goes back into it.
one = a.send("Ada", "Lunch at one?", icon="own3")
check("a message shows", shows(one), now())
s = state()
check("as wide as it should be", s["width"] == WIDTH and 60 <= s["height"] <= 80, (s["width"], s["height"]))
time.sleep(0.3)
picture_of("short")
check("it leaves by itself", gone(2.5) and now()["kept"] == [one], now())
time.sleep(0.3)
check("and the clock is as before", (state()["width"], state()["height"]) == clock_size, clock_size)

# Looks.
settings(seconds=30)
for name, arguments in {
    "long": dict(title="A title that is much too long for one line of this small island, really",
                 body="And a text that goes on and on, over two lines at least, and then it has to end somewhere "
                      "with three small dots because nobody reads a whole letter up here.", icon="own5"),
    "picture": dict(title="Grace Hopper", body="sent a photo", image_data=picture(256, 256)),
    "urgent": dict(title="Disk almost full", body="2 GB left on /home", urgency=urgency(2)),
    "empty": dict(title="", body=""),
    "odd": dict(title="🎉 Party 🎉 tonight", body="<b>Bring</b> something &amp; be there\nor not"),
    "question": dict(title="Pair with Headphones?", body="Code 123 456", icon="own7", expire=0,
                     actions=["no", "No", "yes", "Pair"]),
}.items():
    number = a.send(**arguments)
    check(f"{name}: it shows", shows(number), now())
    s = state()
    check(f"{name}: it fits", s["width"] == WIDTH and s["height"] <= 150, s["height"])
    time.sleep(0.35)
    picture_of(name)
    island("notifications", "close")
    gone()

# Hands.
def ask(**more):
    number = a.send("Question", "Yes or no?", actions=["default", "", "yes", "Yes", "no", "No"], expire=0, **more)
    check("  a question comes", shows(number), now())
    time.sleep(0.35)  # it is too new to be clicked before
    a.heard.clear()
    return number

number = ask()
click(*on_card(90, -30))
check("the left button", ("ActionInvoked", number, "yes") in a.heard and gone(), a.heard)
number = ask()
click(*on_card(-90, -30))
check("the right button", ("ActionInvoked", number, "no") in a.heard and gone(), a.heard)
number = ask()
others = [a.send("Another", ""), a.send("And one more", "")]
point(*on_card(-90, -30))
time.sleep(0.3)
picture_of("pointed")
check("the others wait", now()["shown"] == number and now()["waiting"] == 2, now())
for other in others:
    a.ask("CloseNotification", "u", other)
time.sleep(0.2)
a.heard.clear()
click(*on_card(-20, 24))
check("the x only puts it away", a.heard == [("NotificationClosed", number, 2)] and gone(), a.heard)
number = ask()
point(*on_card(150, 25))
run("wlrctl", "pointer", "click", "right")
time.sleep(0.1)
check("so does the right button of the mouse", a.heard == [("NotificationClosed", number, 2)] and gone(), a.heard)
check("the panel stayed shut", state()["open"] == 0)

away()
mail = window("org.own.Mail")
window("something.else")
b = Sender("org.own.Mail")
number = b.send("New mail", "From Ada", actions=["default", "Open"])
check("mail comes", shows(number))
time.sleep(0.35)
click(*on_card(150, 25))
time.sleep(0.4)
check("a click tells the program", ("ActionInvoked", number, "default") in b.heard, b.heard)
check("and its window comes forward", in_use() == mail and gone(), (in_use(), mail))
run("umbriel", "msg", "window-toggle-fullscreen")
time.sleep(0.4)
away()

# Over a fullscreen window only what is urgent.
number = a.send("Not now", "")
time.sleep(0.4)
check("nothing over a fullscreen window", now()["shown"] is None and state()["hidden"], now())
alarm = a.send("Fire", "", urgency=urgency(2))
check("but what is urgent", shows(alarm) and not state()["hidden"])
island("notifications", "close")
time.sleep(0.6)
check("then it is hidden again", state()["hidden"])
run("umbriel", "msg", "window-toggle-fullscreen")
check("and the other one comes now", shows(number, 1.5), now())
island("notifications", "clear")
gone()

# Fingers.
number = ask()
finger("d", *on_card(90, -30))
finger("u")
time.sleep(0.15)
check("a finger presses a button", ("ActionInvoked", number, "yes") in a.heard and gone(), a.heard)
for name, by in {"up": (0, -90), "left": (-120, 0), "right": (120, 0)}.items():
    number = ask()
    drag(by)
    time.sleep(0.15)
    check(f"swiped {name}: away", a.heard == [("NotificationClosed", number, 2)] and gone(), a.heard)
beside = (int(MIDDLE - WIDTH / 2 + 34), TOP + 30)  # where its picture is, but not when it is half folded
background = colour(*beside)
number = ask()
drag((0, -14))
time.sleep(0.5)
check("a short push: it comes back", now()["shown"] == number and now()["seen"] == 1 and a.heard == [], now())
drag((0, -90), lift=False)
picture_of("folding")
check("nothing of it is outside the island", colour(*beside) == background, (colour(*beside), background))
check("it folds under the finger", 0.05 < now()["seen"] < 0.7, now()["seen"])
finger("c")
time.sleep(0.5)
check("a finger that was taken away did nothing", now()["shown"] == number and now()["seen"] == 1, now())
other = a.send("The next one", "", actions=["ok", "OK"], expire=0)
drag((0, -90), lift=False)
a.ask("CloseNotification", "u", number)
time.sleep(0.3)
finger("u")
check("taken back under the finger: the next one is not thrown away", shows(other), now())
time.sleep(0.35)
drag((0, 200))
time.sleep(0.6)
check("pulled down: the panel", state()["open"] == 1 and now()["shown"] is None, state()["open"])
check("where nothing covers it", now()["seen"] == 0)
number = a.send("While you look elsewhere", "")
time.sleep(0.4)
check("nothing over the open panel", now()["shown"] is None and now()["waiting"] <= 1, now())
island("close")
time.sleep(0.4)
check("the question comes back", now()["shown"] is not None)
island("notifications", "clear")
gone()

# Two fingers on the touchpad: the message, not the volume.
island("volume", "40")
time.sleep(2.2)
number = ask()
point(*on_card(150, 25))
scroll(4, 20)
time.sleep(0.2)
check("pushed up with two fingers: away", a.heard == [("NotificationClosed", number, 2)] and gone(), a.heard)
check("the volume did not change", state()["volume"] == 40, state()["volume"])
away()

# The volume goes first, and the message comes back.
number = ask()
island("volume", "50")
time.sleep(0.4)
s = state()
check("the volume covers it", s["message"] == "volume" and now()["seen"] == 0 and now()["shown"] == number, now())
check("then it is back", shows(number, 3))
island("notifications", "clear")
gone()

# The pointer holds it.
settings(seconds=1)
point(*on_card(150, 5))
number = a.send("Stay", "I am reading")
check("one comes under the pointer", shows(number))
time.sleep(1.6)
check("and stays while it is there", now()["shown"] == number, now())
a.heard.clear()
away()
time.sleep(0.8)
check("and a moment longer", now()["shown"] == number)
check("then it goes", gone(1.8))

# A click that was meant for the clock does not press what has just come.
point(MIDDLE, TOP + 16)
number = a.send("Too fast", "", actions=["default", "Open"])
for _ in range(40):
    if now()["shown"] == number:
        break
run("wlrctl", "pointer", "click", "left")
time.sleep(0.15)
check("too fast to be meant", a.heard == [] and now()["shown"] == number, a.heard)
away()
island("notifications", "clear")
gone()

# A pause in what you do.
settings(seconds=2, pause=0.6)
moving = threading.Event()
moving.set()

def fidget():
    x = 0
    while moving.is_set():
        x = 5 - x
        run("wlrctl", "pointer", "move", str(x or -5), "0")
        time.sleep(0.05)

busy = threading.Thread(target=fidget)
busy.start()
time.sleep(0.2)
number = a.send("When you have a moment", "")
time.sleep(1.5)
check("it waits while the pointer moves", now()["shown"] is None and now()["waiting"] == 1, now())
ask()  # a question does not wait
island("notifications", "close")
moving.clear()
busy.join()
check("it comes at the next pause", shows(number, 1.6), now())
check("and leaves", gone(3))

# Music has its place beside the clock, and gives it up meanwhile.
player = StandIn("standin")
player.say(status="Playing", title="A Song", artist="Somebody", length=200, position=20)
number = ask()
picture_of("music")
s = state()
check("as wide with music as without", s["width"] == WIDTH, s["width"])
island("notifications", "clear")
check("then the music is back", gone() and state()["width"] > clock_size[0], state()["width"])
player.quit()
time.sleep(0.6)

# Rest.
number = ask()
time.sleep(0.5)
before, used = state()["drawn"], processor_time(process)
time.sleep(2)
check("a message that stays draws nothing", state()["drawn"] - before <= 1, state()["drawn"] - before)
check("and costs nothing", processor_time(process) - used <= 10, processor_time(process) - used)
island("notifications", "clear")

island("quit")
process.wait(3)
finish()
