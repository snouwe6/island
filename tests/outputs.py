"""Where the sound comes out: the page Sound, its ways in, and a stream that really moves.

    tests/run python3 tests/outputs.py target/release/island [FOLDER FOR PICTURES]
"""
from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
ROW = 6 + 146 + 20


def until(what, seconds=3):
    end = time.time() + seconds
    while not (good := what()) and time.time() < end:
        time.sleep(0.05)
    return good


def settle(seconds=4):
    end, before = time.time() + seconds, -1
    while time.time() < end and (now := state()["drawn"]) != before:
        before = now
        time.sleep(0.15)


def in_use():
    return run("pactl", "get-default-sink")


def playing_on():
    """The output that the test's own stream plays on."""
    numbers = {line.split()[0]: line.split()[1] for line in run("pactl", "list", "short", "sinks").splitlines()}
    streams = run("pactl", "list", "short", "sink-inputs").splitlines()
    return numbers.get(streams[0].split()[1]) if streams else None


def said():
    return island("output").splitlines()


def picture(name, area="440,0 560x470"):
    if PICTURES:
        run("grim", "-s", "2", "-g", area, f"{PICTURES}/outputs-{name}.png")


server = start_sound()
run("pactl", "set-default-sink", "speaker")
process = start_island()
keyboard = start_keyboard()
island("place", "top")
point(200, 700)
stream = subprocess.Popen(["pacat", "--playback", "/dev/zero"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
until(playing_on)

check("both outputs, and which is in use", until(lambda: said() == ["Speaker (in use)", "Headphones"]), said())
check("a function chooses one, however it is written", island("output", "headphones") == "Headphones", in_use())
check("the sound server follows", until(lambda: in_use() == "headphones"), in_use())
check("and what plays moves along", until(lambda: playing_on() == "headphones"), playing_on())
check("the next one", island("output", "next") == "Speaker" and until(lambda: in_use() == "speaker"), in_use())
check("one that is not there", island("output", "Kitchen").startswith("error"), island("output", "Kitchen"))

island("open")
settle()
key("-M", "ctrl", "-k", "s", "-m", "ctrl")
settle()
check("Ctrl+S opens the page", state()["page"] == "sound" and state()["found"] == ["Speaker", "Headphones"], state()["found"])
picture("page")
click(720, ROW + 40)
check("a click chooses", until(lambda: in_use() == "headphones"), in_use())
settle()
check("and the page stays, to try another", (state()["open"] > 0.99, state()["page"]) == (True, "sound"))
key("-k", "Up")
key("-k", "Return")
check("so does Enter", until(lambda: in_use() == "speaker"), in_use())
island("touch", "d", "720", str(ROW + 40), "0.01")
island("touch", "u", "0.05")
check("and a finger", until(lambda: in_use() == "headphones"), in_use())

unplugged = run("pactl", "load-module", "module-null-sink", "sink_name=usb", "sink_properties=device.description=Desk")
check("a new one appears on the open page", until(lambda: "Desk" in state()["found"]), state()["found"])
run("pactl", "unload-module", unplugged)
check("and goes when it is unplugged", until(lambda: "Desk" not in state()["found"]), state()["found"])
key("-k", "Escape")
settle()
click(460 + 175, 6 + 416)
settle()
check("the word at the bottom opens it too", state()["page"] == "sound", state()["page"])
island("close")
settle()

island("volume", "50")
time.sleep(0.5)
picture("headphones", "560,0 320x60")
symbol = [colour(x, y) for x in range(575, 625) for y in (14, 23)]
island("output", "speaker")
until(lambda: in_use() == "speaker")
time.sleep(0.4)
island("volume", "50")
time.sleep(0.5)
picture("speaker", "560,0 320x60")
check("the volume says where it goes", symbol != [colour(x, y) for x in range(575, 625) for y in (14, 23)])

stream.kill()
server.kill()
check("no sound server, nothing to choose", until(lambda: island("output").startswith("error")), island("output"))
process.terminate()
finish()
