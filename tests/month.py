"""The calendar: its doors, today, going by day, week and month, and what the field says about a day.

    tests/run python3 tests/month.py target/release/island [FOLDER FOR PICTURES]
"""
from datetime import date, timedelta

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
os.environ.update(XDG_DATA_HOME=own_programs(12), XDG_DATA_DIRS="/nowhere")
LEFT, TOP = 460, 6
WIDTH, HEIGHT = 488 / 7, 36  # of a day


def until(what, seconds=3):
    end = time.time() + seconds
    while not (good := what()) and time.time() < end:
        time.sleep(0.03)
    return good


def picture(name):
    if PICTURES:
        subprocess.run(["grim", "-s", "2", "-g", "430,0 580x470", f"{PICTURES}/calendar-{name}.png"])


def first_place(day, sunday=False):
    """The day in the upper left corner of this one's month."""
    first = day.replace(day=1)
    return first - timedelta(days=(first.weekday() + sunday) % 7)


def place(day, month=None, sunday=False):
    """On the screen: the middle of this day, while the month of `month` shows."""
    n = (day - first_place(month or day, sunday)).days
    return LEFT + 16 + WIDTH * (n % 7 + 0.5), TOP + 146 + 24 + HEIGHT * (n // 7 + 0.5)


def day():
    return state().get("day")


def there(wanted):
    return until(lambda: day() == wanted.isoformat())


def month_later(day, by):
    n = day.year * 12 + day.month - 1 + by
    first = date(n // 12, n % 12 + 1, 1)
    last = (first + timedelta(days=31)).replace(day=1) - timedelta(days=1)
    return first.replace(day=min(day.day, last.day))


start_bus()
process = start_island()
start_keyboard()
island("place", "top")
island("open")
until(lambda: state()["open"] > 0.99 and state()["keyboard"])
time.sleep(0.3)
today = date.today()

# Doors.
click(LEFT + 520 - 60, TOP + 55)
check("a click on the date opens it", until(lambda: state()["page"] == "calendar"), state()["page"])
check("it begins with today", there(today), day())
check("the field says which day that is", state().get("says") == f"{today:%A} {today.day} {today:%B %Y}, today", state().get("says"))
time.sleep(0.4)
picture("today")
key("-k", "Escape")
check("Escape goes back", until(lambda: state()["page"] == "programs"), state()["page"])
key("-M", "ctrl", "-k", "d", "-m", "ctrl")
check("Ctrl+D", until(lambda: state()["page"] == "calendar"))
click(*tab("programs"))
click(*tab("calendar"))
check("the tab", until(lambda: state()["page"] == "calendar"))

# Keys, over the ends of months and years.
now = today
for name, by in [("Right", 1), ("Down", 7), ("Left", -1), ("Up", -7), ("Up", -7), ("Up", -7), ("Up", -7), ("Up", -7), ("Up", -7)]:
    key("-k", name)
    now += timedelta(days=by)
check("arrows go by day and week, also into another month", there(now), (day(), str(now)))
ago = (today - now).days
check("and it says how long ago", state()["says"].endswith(f", {ago} days ago"), state()["says"])
key("-k", "Home")
check("Home is today", there(today), day())
for _ in range(13):
    key("-k", "Next")
check("Page Down is a month, over the new year", there(month_later(today, 13)), day())
time.sleep(0.3)
picture("next-year")
key("-k", "Prior")
check("Page Up goes back", there(month_later(today, 12)), day())
key("-k", "Return")
check("Enter is today again", there(today), day())
key("-k", "Right")
check("tomorrow is called so", until(lambda: state()["says"].endswith(", tomorrow")), state()["says"])
key("q")
check("letters do nothing", (state()["query"], state()["page"]) == ("", "calendar") and there(today + timedelta(days=1)))
key("-k", "Home")

# Pointer.
other = today.replace(day=10 if today.day != 10 else 11)
point(*place(other))
check("the day under the pointer is the chosen one", there(other), day())
outside = first_place(today)
if outside.month == today.month:
    outside = first_place(today) + timedelta(days=41)
point(*place(outside, today))
check("also one of the month beside it, which stays where it is", there(outside), day())
point(*place(other))
check("so the days have not moved", there(other), day())
click(*place(outside, today))
point(*place(outside.replace(day=15)))
check("a click goes to its month", there(outside.replace(day=15)), day())

# Two fingers, a finger, the arrows beside the field.
key("-k", "Home")
there(today)
point(*place(other))
there(other)
scroll(8, 8)
after = month_later(other, 1)
check("two fingers turn one month", until(lambda: day()[:7] == f"{after:%Y-%m}"), day())
time.sleep(0.4)
scroll(-8, 8)
check("and back", until(lambda: day()[:7] == f"{today:%Y-%m}"), day())
x, y = map(int, place(today.replace(day=14)))
for words in [f"d {x} {y} 1"] + [f"m {x - 12 * n} {y} {1 + n / 100}" for n in range(1, 12)] + ["u 1.2"]:
    island("touch", *words.split())
check("a finger sideways too, and the panel stays", until(lambda: day()[:7] == f"{after:%Y-%m}") and state()["open"] > 0.99, day())
click(LEFT + 520 - 28 - 40, TOP + 111)
check("the arrow beside the field goes back", until(lambda: day()[:7] == f"{today:%Y-%m}"), day())
click(LEFT + 520 - 28 - 8, TOP + 111)
check("the other one on", until(lambda: day()[:7] == f"{after:%Y-%m}"), day())
check("the panel is as it was", (state()["height"], state()["width"], state()["open"]) == (448, 520, 1), state()["height"])

# The week may begin on Sunday.
settings = os.path.join(os.environ["XDG_CONFIG_HOME"], "island", "config.toml")
os.makedirs(os.path.dirname(settings), exist_ok=True)
with open(settings, "w") as f:
    f.write('[clock]\nweek = "sunday"\n')
time.sleep(0.5)
key("-k", "Home")
there(today)
point(*place(other, sunday=True))
check("a week from Sunday", there(other), day())
picture("sunday")

island("type", "prog")
check("typing by a function goes to the programs", until(lambda: state()["page"] == "programs" and state()["query"] == "prog"), state()["page"])
island("page", "calendar")
time.sleep(1)
used, drawn = processor_time(process), state()["drawn"]
time.sleep(3)
check("rests", processor_time(process) - used <= 10 and state()["drawn"] - drawn <= 1, state()["drawn"] - drawn)
check("small", memory(process) < 16, memory(process))
process.terminate()
finish()
