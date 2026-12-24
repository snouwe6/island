"""Letters that the island's own font lacks: emoji, Japanese, Arabic. And letters that nobody has.

    tests/run python3 tests/scripts.py target/release/island [FOLDER FOR PICTURES]
"""
import pathlib
import shutil

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
CARD = "545,10 350x70"
start_bus()
from sender import *  # noqa: E402  (it needs the bus)

BOX = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
SETTINGS = BOX / "config/island/config.toml"
SETTINGS.parent.mkdir(parents=True, exist_ok=True)
SETTINGS.write_text("[notifications]\nseconds = 10\npause = 0\n")

# Counts how often the system is asked for a font.
asked = BOX / "asked"
asked.write_text("")
(BOX / "bin").mkdir()
(BOX / "bin/fc-match").write_text(f'#!/bin/sh\necho "$@" >>{asked}\nexec {shutil.which("fc-match")} "$@"\n')
(BOX / "bin/fc-match").chmod(0o755)
ALL = os.environ["PATH"]
os.environ["PATH"] = f"{BOX}/bin:{ALL}"


def questions():
    return len(asked.read_text().splitlines())


def look(name=None, area=CARD):
    """Every point of the area, once nothing moves any more."""
    drawn, end = None, time.time() + 3
    while time.time() < end and drawn != (drawn := state()["drawn"]):
        time.sleep(0.15)
    if name and PICTURES:
        run("grim", "-s", "2", "-g", area, f"{PICTURES}/scripts-{name}.png")
    raw = subprocess.run(["grim", "-s", "1", "-t", "ppm", "-g", area, "-"], capture_output=True).stdout
    raw = raw[-350 * 70 * 3:]
    return [tuple(raw[n:n + 3]) for n in range(0, len(raw), 3)]


def colourful(points):
    return sum(max(p) - min(p) > 90 for p in points)


def show(title, body="", name=None):
    island("notifications", "clear")
    time.sleep(0.4)
    a.send(title, body)
    time.sleep(0.4)
    return look(name)


process = start_island()
a = Sender("Tester")
point(200, 700)

plain = show("Plain words", "and nothing else")
check("plain words ask for no other font", questions() == 0 and colourful(plain) == 0, (questions(), colourful(plain)))
before = own_memory(process)

party = show("Party 🎉 tonight ❤️", "👨‍👩‍👧‍👦 🇫🇷 👍🏽 1️⃣ are all coming", "emoji")
check("emoji are there, in colour", colourful(party) > 150, colourful(party))
check("one question was enough", questions() == 1, asked.read_text())

one, two = show("日本語の手紙", "", "japanese"), show("漢字仮名交文")
check("Japanese letters are letters, not boxes", one != two)
check("in the shapes of Japan", "CJK JP" in asked.read_text(), asked.read_text())
show("今日は天気がいいから散歩しましょう", "吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。何でも薄暗いじめじめした所で", "wrapped")
one, two = show("سلام عليكم", "مرحبا 123 abc", "arabic"), show("شكرا جزيلا")
check("Arabic too", one != two)
show("नमस्ते שלום สวัสดี", "Zażółć gęślą jaźń, Привет, 한국어", "mixed")
check("a handful of questions in all", questions() <= 9, asked.read_text())
grown = own_memory(process) - before
check("their fonts stay out of our memory", grown < 4, f"{grown:.1f} MB, all in all {memory(process)} MB")

so_far = questions()
show("".join(chr(0xE000 + n) for n in range(60)), "".join(chr(0x0870 + n) + chr(0x1E900 + n) for n in range(60)))
show("".join(chr(0x10FF00 + n) for n in range(60)), "".join(chr(0x13000 + 7 * n) for n in range(120)))
check("strange letters cause no flood of questions", questions() - so_far <= 30, questions() - so_far)

island("notifications", "clear")
time.sleep(1)
used, drawn, so_far = processor_time(process), state()["drawn"], questions()
time.sleep(3)
check("at rest nothing happens", processor_time(process) - used <= 10 and questions() == so_far,
      (processor_time(process) - used, state()["drawn"] - drawn))

for title in ("🎉 Party", "日本語", "سلام"):
    a.send(title, "😀 " * 40)
island("notifications", "open")
time.sleep(0.8)
if PICTURES:
    run("grim", "-s", "2", "-g", "455,0 530x450", f"{PICTURES}/scripts-list.png")
check("the list has them", state()["found"][1:4] == ["سلام", "日本語", "🎉 Party"], state()["found"])
island("quit")
process.wait(5)

# A computer without fontconfig.
os.environ["PATH"] = "/nowhere"
process = subprocess.Popen([ISLAND])
os.environ["PATH"] = ALL
time.sleep(0.7)
check("without fontconfig there are boxes, but it runs", colourful(show("Party 🎉", "日本")) == 0 and process.poll() is None)
process.terminate()
finish()
