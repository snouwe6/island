"""Screens that come and go: a cable pulled out, a laptop's lid, a monitor that was switched off.

    tests/run python3 tests/screens.py target/release/island [FOLDER FOR PICTURES]
"""
from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None


def screens():
    return json.loads(run("umbriel", "outputs", "--json") or "[]")


def plug(name):
    run("umbriel", "output-create", name, "1920x1080@60")


def unplug(name):
    run("umbriel", "output-destroy", name)


def answers():
    """What `state` says, or nothing: here an island that has ended is a failed check, not a broken test."""
    asked = subprocess.run([ISLAND, "msg", "state"], capture_output=True, text=True)
    return json.loads(asked.stdout) if asked.stdout.startswith("{") else {}


def until(true, seconds=4):
    end = time.time() + seconds
    while time.time() < end:
        if true():
            return True
        time.sleep(0.05)
    return False


def is_on(name, x=960):
    now = answers()
    return now.get("screen") == name and abs(now["x"] - x) < 1


def is_seen(name):
    """The clock's figures are really on this screen, at the top in the middle."""
    picture = subprocess.run(["grim", "-o", name, "-t", "ppm", "-"], capture_output=True).stdout
    if not picture:
        return False
    size, start = picture.split(b"\n", 3)[1], len(b"\n".join(picture.split(b"\n", 3)[:3])) + 1
    width = int(size.split()[0])
    rows = (picture[start + (y * width + 960 - 40) * 3:][:240] for y in range(8, 36))
    return max(max(row) for row in rows) > 200


def has_name(name="org.freedesktop.Notifications"):
    return "true" in run("dbus-send", "--session", "--print-reply", "--dest=org.freedesktop.DBus", "/",
                         "org.freedesktop.DBus.NameHasOwner", f"string:{name}")


def effort():
    """Processor time in seconds, and how often it woke up, over all its threads."""
    ticks = sum(map(int, open(f"/proc/{process.pid}/stat").read().rsplit(")", 1)[1].split()[11:13]))
    wakes = 0
    for thread in os.listdir(f"/proc/{process.pid}/task"):
        for line in open(f"/proc/{process.pid}/task/{thread}/status"):
            if line.startswith("voluntary"):
                wakes += int(line.split()[1])
    return ticks / os.sysconf("SC_CLK_TCK"), wakes


def types(word):
    """The panel opens and takes these letters."""
    island("open")
    time.sleep(0.6)
    key(word)
    time.sleep(0.2)
    good = answers().get("query") == word
    island("close")
    time.sleep(0.5)
    return good


start_bus()
os.environ["XDG_DATA_HOME"] = own_programs()
keyboard = start_keyboard()
process = start_island()
alive = lambda: process.poll() is None
island("place", "top")
check("it begins on the only screen", is_on("HEADLESS-1", 720), answers().get("screen"))
run("umbriel", "config", "set", "output.HEADLESS-1.scale", "1.0")
check("a screen of another size: in its middle again", until(lambda: is_on("HEADLESS-1")), answers().get("x"))

plug("second")
time.sleep(0.5)
island("open")
time.sleep(0.6)
unplug("HEADLESS-1")
check("its screen is gone, it is not", not until(lambda: not alive(), 1), process.poll())
check("it is on the other one, in the middle", until(lambda: is_on("second")), answers().get("screen"))
check("closed", until(lambda: answers().get("open") == 0), answers().get("open"))
check("and to be seen", until(lambda: is_seen("second")))
check("typing goes on there", types("pro"))
if PICTURES:
    run("grim", "-o", "second", f"{PICTURES}/screens-second.png")

unplug("second")
time.sleep(1)
check("no screen at all: it waits", alive() and not screens(), process.poll())
check("it still answers", answers().get("screen") == "", answers().get("screen"))
check("and says why it cannot open", "no screen" in island("open"), island("open"))
check("messages still arrive", has_name())
if alive():
    before = effort()
    time.sleep(3)
    seconds, wakes = (b - a for a, b in zip(before, effort()))
    check("waiting costs nothing", seconds <= 0.02 and wakes <= 12, f"{seconds:.2f} s, woke {wakes} times")
plug("third")
check("a screen comes: there it is", until(lambda: is_on("third")), answers().get("screen"))
check("to be seen", until(lambda: is_seen("third")))
check("and typing works", types("pro"))

if alive():
    files = lambda: len(os.listdir(f"/proc/{process.pid}/fd"))
    threads = lambda: len(os.listdir(f"/proc/{process.pid}/task"))
    sizes = []
    for n in range(20):
        unplug("third" if n == 0 else f"round{n - 1}")
        time.sleep(0.1)
        plug(f"round{n}")
        good = until(lambda: is_on(f"round{n}"))
        if not good:
            break
        sizes.append((files(), threads(), own_memory(process)))
    check("twenty times in a row", good and alive(), n + 1)
    # The lowest of several: for a moment there is always something more.
    early, late = ([min(kind) for kind in zip(*part)] for part in (sizes[5:10], sizes[-5:]))
    check("nothing is left behind", late[:2] <= early[:2] and late[2] - early[2] < 0.5,
          (early, late, largest_memory(process)))
    unplug(f"round{n}")
    island("quit")
    try:
        process.wait(3)
    except subprocess.TimeoutExpired:
        pass
check("it ends without a screen", process.poll() == 0, process.poll())
for screen in screens():
    unplug(screen["name"])
process = start_island()
check("started before there is a screen", alive(), process.poll())
plug("late")
check("it comes with the first one", until(lambda: is_on("late") and is_seen("late")), answers().get("screen"))
island("quit")
until(lambda: not alive(), 3)
if alive():
    process.kill()
keyboard.kill()
finish()
