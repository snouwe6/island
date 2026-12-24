"""The tabs at the bottom of the panel: one thing per page, and every way to change it.

    tests/run python3 tests/tabs.py target/release/island [FOLDER FOR PICTURES]
"""
from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
os.environ.update(XDG_DATA_HOME=own_programs(12), XDG_DATA_DIRS="/nowhere")
LEFT, TOP, WIDTH, HEIGHT = 460, 6, 520, 448
ALL = ["programs", "sound", "network", "bluetooth", "messages", "calendar", "settings"]


def until(what, seconds=3):
    end = time.time() + seconds
    while not (good := what()) and time.time() < end:
        time.sleep(0.03)
    return good


def picture(name):
    if PICTURES:
        subprocess.run(["grim", "-g", "430,0 580x470", f"{PICTURES}/tabs-{name}.png"])


def middle(n, count=len(ALL)):
    """On the screen: the middle of this tab."""
    return LEFT + 16 + (WIDTH - 32) / count * (n + 0.5), TOP + HEIGHT - 32


def page():
    return state()["page"]


def turned(name):
    return until(lambda: page() == name)


start_bus()
process = start_island()
start_keyboard()
island("place", "top")
island("open")
until(lambda: state()["open"] > 0.99 and state()["keyboard"])
check("it begins with the programs", page() == "programs", page())
check("the panel has its size", until(lambda: (state()["width"], state()["height"]) == (WIDTH, HEIGHT)), (state()["width"], state()["height"]))
check("the tabs are known", state().get("tabs") == ALL, state().get("tabs"))
time.sleep(0.4)
for n, name in enumerate(ALL):
    click(*middle(n))
    check(f"a click opens {name}", turned(name), page())
    time.sleep(0.35)
    picture(name)
    check("and the panel stays as it is", (state()["width"], state()["height"]) == (WIDTH, HEIGHT), state()["height"])

# Keys.
key("-M", "ctrl", "-k", "Tab", "-m", "ctrl")
check("Ctrl+Tab goes on, round to the first", turned("programs"), page())
key("-M", "ctrl", "-M", "shift", "-k", "Tab", "-m", "shift", "-m", "ctrl")
check("with Shift back", turned("settings"), page())
key("-M", "ctrl", "2", "-m", "ctrl")
check("Ctrl+2 is the second", turned("sound"), page())
key("-M", "ctrl", "9", "-m", "ctrl")
check("Ctrl+9 is none, nothing happens", page() == "sound", page())
key("-k", "Escape")
check("Escape goes to the programs", turned("programs") and state()["open"] > 0.99, page())

# Two fingers over the tabs, one page a swipe. Over the list they scroll it.
point(*middle(2))
scroll(6, 8)
check("a swipe over the tabs turns one page", turned("sound"), page())
time.sleep(0.6)
scroll(-6, 8)
check("and back", turned("programs"), page())
time.sleep(0.6)
point(LEFT + 200, TOP + 200)
scroll(15, 6)
time.sleep(0.3)
check("over the list no page is turned", page() == "programs" and state()["chosen"] > 0, (page(), state()["chosen"]))

# A finger.
x, y = map(int, middle(6))
for words in (f"d {x} {y} 1", f"m {x + 2} {y + 2} 1.05", "u 1.1"):
    island("touch", *words.split())
check("a tap opens a page too", turned("settings"), page())

# A finger along the tabs, one page however far it goes.
for words in [f"d {x} {y} 2"] + [f"m {x + 12 * n} {y} {2 + n / 100}" for n in range(1, 12)] + ["u 2.2"]:
    island("touch", *words.split())
check("a finger along the tabs turns one page", turned("calendar"), page())
click(*middle(6))
turned("settings")

# Settings: what were words at the bottom.
found = state()["found"]
check("the look and the place have their page", found[:3] == ["Programs", "Tint", "Clock"], found)
before = state()["grid"], state()["tint"], state()["place"]
for n in range(3):
    click(LEFT + 200, TOP + 146 + 40 * n + 19)
    time.sleep(0.15)
after = state()["grid"], state()["tint"], state()["place"]
check("a click changes each", all(a != b for a, b in zip(before, after)), (before, after))
check("and the page stays", page() == "settings" and state()["open"] > 0.99, page())
picture("settings-changed")
place = state()["place"]
key("-M", "ctrl", "-k", "p", "-m", "ctrl")
check("the keys for them work here too", state()["place"] != place, state()["place"])
key("-k", "Escape")
turned("programs")
time.sleep(0.3)
picture("icons")

# The highlight travels, and then it rests.
frames = state()
for _ in range(4):
    island("page", "bluetooth")
    time.sleep(0.25)
    island("page", "programs")
    time.sleep(0.25)
check("smooth", state()["late"] - frames["late"] <= 1, state()["late"] - frames["late"])
time.sleep(1)
used, drawn = processor_time(process), state()["drawn"]
time.sleep(3)
check("rests", processor_time(process) - used <= 10 and state()["drawn"] - drawn <= 1, state()["drawn"] - drawn)

# Which tabs, and in what order.
settings = os.path.join(os.environ["XDG_CONFIG_HOME"], "island", "config.toml")
os.makedirs(os.path.dirname(settings), exist_ok=True)
with open(settings, "w") as f:
    f.write('[panel]\ntabs = ["messages", "sound"]\n')
check("the setting is followed, the programs are always there", until(lambda: state().get("tabs") == ["programs", "messages", "sound"]), state().get("tabs"))
click(*middle(1, 3))
check("in its order", turned("messages"), page())
island("page", "wifi")
check("a page without a tab still opens by its name", turned("network"), page())
picture("three")


def lit(count):
    """Which tabs have the light behind them: the lower left corner of each is looked at, where no sign is."""
    return [n for n in range(count) if max(pixels(int(middle(n, count)[0]) - 20, TOP + HEIGHT - 16, 3, 3)[-27:]) > 12]


key("-k", "Escape")
time.sleep(0.4)
check("the light is behind the open tab", lit(3) == [0], lit(3))
with open(settings, "w") as f:
    f.write('[panel]\ntabs = ["messages", "sound", "programs"]\n')
until(lambda: state().get("tabs") == ["messages", "sound", "programs"])
time.sleep(0.4)
check("also when the settings move that tab", lit(3) == [2], lit(3))
process.terminate()
process.wait()
process = start_island()
island("place", "top")
island("open")
until(lambda: state()["open"] > 0.99)
time.sleep(0.4)
check("and in a new island", lit(3) == [2], lit(3))
process.terminate()
finish()
