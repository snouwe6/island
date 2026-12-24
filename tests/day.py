"""A whole day, faster: songs, messages, windows, screens, volume, timers, pages and fingers, again and again.
Afterwards it must be as small, as quiet and as quick as after the first hour.

    tests/run python3 tests/day.py target/release/island [SECONDS] [FILE FOR THE NUMBERS] [SEED]

A minute finds what is lost with every round. What is lost rarely needs hours: 14400 is a good night.
"""
import pathlib
import random

from helpers import *

SECONDS = float(sys.argv[2]) if len(sys.argv) > 2 else 45
NUMBERS = open(sys.argv[3], "w") if len(sys.argv) > 3 else None
SEED = int(sys.argv[4]) if len(sys.argv) > 4 else 1
chance = random.Random(SEED)
box = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
SETTINGS = box / "config/island/config.toml"
PLAIN = "[music]\npaused_seconds = 0.5\n"  # or every round would wait for the cover to leave
PAGES = ["programs", "sound", "wifi", "bluetooth", "messages", "calendar", "settings"]

start_bus()
system = start_system_bus()
from sender import *  # noqa: E402  (it needs the bus)

os.environ["XDG_DATA_HOME"] = own_programs()
SETTINGS.parent.mkdir(parents=True, exist_ok=True)
SETTINGS.write_text(PLAIN)


def start_bluez():
    new = subprocess.Popen([sys.executable, os.path.join(os.path.dirname(__file__), "devices.py")],
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    atexit.register(new.kill)
    new.stdout.readline()  # ready
    return new


keyboard = start_keyboard()
bluez = start_bluez()
sound = start_sound()
process = start_island()
player = StandIn("one")
mail = Sender("Mail")
screen, count, windows = "HEADLESS-1", 0, []


def songs():
    cover = box / f"cover{count % 3}.png"
    draw_cover(cover, 60 + count % 150)
    player.say(status="Playing", title=f"Song {count}", artist=f"Somebody {count % 7}", length=200, id=count, cover=f"file://{cover}")
    island("music", chance.choice(["toggle", "next", "previous", "jump +10"]))


def another_player():
    global player
    player.quit()
    player = StandIn(f"player{count}")


def messages():
    first = mail.send(f"Message {count}", "Some words " * chance.randint(0, 30), image_data=picture(200, 150))
    mail.send(f"Changed {count}", replaces=first)
    for n in range(chance.randint(0, 12)):
        mail.send(f"One of many {n}", expire=200)
    island("notifications", "clear")


def sounds():
    for _ in range(5):
        run("pactl", "set-sink-volume", "@DEFAULT_SINK@", f"{chance.randint(0, 100)}%")
    run("pactl", "set-default-sink", chance.choice(["speaker", "headphones"]))


def another_sound_server():
    global sound
    sound.kill()
    sound.wait()
    (box / "pulse/native").unlink(missing_ok=True)
    (box / "pulse/pid").unlink(missing_ok=True)
    sound = start_sound()


def another_bluez():
    """It restarts while its page is open, sometimes with a pause."""
    global bluez
    island("page", "bluetooth")
    bluez.kill()
    bluez.wait()
    time.sleep(chance.choice([0, 0.4]))
    bluez = start_bluez()


def pages():
    for page in chance.sample(PAGES, 4):
        island("page", page)
        time.sleep(0.12)  # often before the last movement has ended
    key(chance.choice(["pro", "a", "music", "ß中"]))
    island("close")


def timers():
    island("timer", f"{chance.randint(1, 50)} min tea {count}")
    island("open")
    time.sleep(0.2)
    island("timer", "stop")
    island("close")


def fingers():
    now = 0.0
    for kind, *at in [("d", 720, 10), *(("m", 720 + chance.randint(-9, 9), 10 + 20 * n) for n in range(12)), ("u",)]:
        now += 0.016
        island("touch", kind, *(str(n) for n in at), f"{now:.3f}")
    time.sleep(0.2)
    island("close")


def some_windows():
    windows.append(start_window())
    time.sleep(0.4)
    if len(windows) > 2:
        gone = windows.pop(0)
        gone.kill()
        gone.wait()


def screens():
    global screen
    run("umbriel", "output-create", f"screen{count}", "1920x1080@60")
    time.sleep(0.1)
    run("umbriel", "output-destroy", screen)
    screen = f"screen{count}"
    time.sleep(0.3)


def choices():
    SETTINGS.write_text(f"{PLAIN}[panel]\nwidth = {chance.choice([420, 520, 600])}\n")
    island("place", chance.choice(["top", "follow", "visit"]))
    island("tint")
    island("apps")


def everybody_asks():
    asking = [subprocess.Popen([ISLAND, "msg", "state"], stdout=subprocess.DEVNULL) for _ in range(30)]
    for one in asking:
        one.wait()


def rest():
    """Back to the clock and nothing else, or the numbers of two rounds cannot be compared.
    Returns the seconds until nothing moved any more."""
    player.say(status="Stopped")
    for window in windows:
        window.kill()
        window.wait()
    windows.clear()
    island("notifications", "clear")
    island("timer", "stop")
    island("close")
    SETTINGS.write_text(PLAIN)
    began, still, drawn = time.time(), time.time(), None
    # Longer than a message about the volume stays.
    while time.time() - still < 1.6 and time.time() - began < 8:
        now = state()["drawn"]
        if now != drawn:
            still, drawn = time.time(), now
        time.sleep(0.05)
    return round(still - began, 1)


def numbers():
    ticks = sum(map(int, open(f"/proc/{process.pid}/stat").read().rsplit(")", 1)[1].split()[11:13]))
    children = run("pgrep", "-c", "-P", str(process.pid))
    before = time.perf_counter()
    drawn = state()["drawn"]
    asked = (time.perf_counter() - before) * 1000
    return {"memory": own_memory(process), "files": len(os.listdir(f"/proc/{process.pid}/fd")),
            "threads": len(os.listdir(f"/proc/{process.pid}/task")), "children": int(children or 0),
            "ms": round(asked, 1), "drawn": drawn, "ticks": ticks}


# Whatever starts once and then stays belongs to the start, such as the search for a font with this letter.
island("open")
time.sleep(0.5)
key("中")
island("close")

ACTS = [songs, messages, sounds, pages, timers, fingers, some_windows, screens, choices, everybody_asks]
RARE = [another_player, another_sound_server, another_bluez]
seen, began, broken = [], time.time(), None
while time.time() - began < SECONDS and not broken:
    acts = [*ACTS, *(RARE if count % 4 == 3 else [])]
    chance.shuffle(acts)
    for act in acts:
        count += 1
        act()
        if process.poll() is not None:
            broken = f"{act.__name__} in round {len(seen) + 1}, code {process.poll()}"
            break
    if broken:
        break
    quiet = rest()
    one = numbers()
    time.sleep(1)
    two = numbers()
    # Its clock may turn over in that second: one picture.
    one["quiet after"] = quiet
    one["at rest"], one["busy"] = two["drawn"] - one["drawn"], two["ticks"] - one["ticks"]
    seen.append(one)
    if NUMBERS:
        print(json.dumps({"after": round(time.time() - began), **one}), file=NUMBERS, flush=True)

check("it lives through all of it", not broken, broken or f"{len(seen)} rounds, {count} acts")
if not broken:
    check("the clock is there", state()["screen"] == screen and state()["open"] == 0, (state()["screen"], screen))
    # The start is warming up. After it, the lowest of a few rounds may not go up.
    part = max(len(seen) // 4, 1)
    early, late = seen[part:part * 2] or seen, seen[-part:]
    lowest = lambda rounds, what: min(r[what] for r in rounds)
    for what, more in [("memory", 1), ("files", 0), ("threads", 0), ("children", 0), ("ms", 20)]:
        a, b = lowest(early, what), lowest(late, what)
        check(f"no more {what} than before", b <= a + more, f"{a} -> {b}" + (f" {largest_memory(process)}" if b > a + more else ""))
    check("it soon comes to rest", max(r["quiet after"] for r in seen) < 4, max(r["quiet after"] for r in seen))
    # One picture: the minute was over.
    check("nothing is drawn at rest", max(r["at rest"] for r in seen) <= 1, [r["at rest"] for r in seen][-8:])
    check("and nothing is worked at", sorted(r["busy"] for r in seen)[len(seen) // 2] == 0, [r["busy"] for r in seen][-8:])
    island("quit")
    check("it ends when it is told to", process.wait(3) == 0)
finish()
