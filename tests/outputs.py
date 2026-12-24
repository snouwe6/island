"""Where the sound comes out: the page Sound, its ways in, and a stream that really moves.

    tests/run python3 tests/outputs.py target/release/island [FOLDER FOR PICTURES]
"""
from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
VOLUME = 6 + 146 + 80 + 19  # its row, below the player
ROW = VOLUME + 40  # the first output
BAR = 460 + 128, 460 + 520 - 76  # the volume's bar on that row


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
check("Ctrl+S opens the page", state()["page"] == "sound" and state()["found"] == ["Volume", "Speaker", "Headphones"], state()["found"])
picture("page")

# The volume, on its own row.
volume = lambda: state()["volume"]
across = lambda part: int(BAR[0] + (BAR[1] - BAR[0]) * part)
click(across(0.5), VOLUME)
check("a click on the bar sets the volume", until(lambda: volume() == 50), volume())
island("touch", "d", str(across(0.5)), str(VOLUME), "1")
for n in range(1, 11):
    island("touch", "m", str(across(0.5 + 0.03 * n)), str(VOLUME + 2 * n), str(1 + n / 50))
check("a finger drags it, also when it slips off the row", until(lambda: volume() == 80), volume())
island("touch", "u", "1.3")
check("the sound server hears it", until(lambda: "80%" in run("pactl", "get-sink-volume", in_use())))
point(across(0.5), VOLUME)
check("a pointer that only passes changes nothing", volume() == 80, volume())
key("-k", "Right")
check("Right is louder", until(lambda: volume() == 85), volume())
key("-k", "Left")
key("-k", "Left")
check("Left is softer", until(lambda: volume() == 75), volume())
key("-k", "Return")
check("Enter mutes", until(lambda: state()["muted"]), state()["muted"])
picture("muted")
click(460 + 37, VOLUME)
check("the sign brings the sound back", until(lambda: not state()["muted"]), state()["muted"])
check("nothing about it in the header, it is already here", state()["message"] is None, state()["message"])
check("the page stays open", (state()["open"] > 0.99, state()["page"]) == (True, "sound"))
island("volume", "40")
check("a change from elsewhere shows on the row", until(lambda: volume() == 40) and state()["message"] is None, volume())
picture("volume")
key("sp")
check("the search finds outputs", until(lambda: state()["found"] == ["Speaker"]), state()["found"])
key("-k", "Left")
check("and Left leaves the volume alone then", volume() == 40, volume())
key("-k", "Escape")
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
click(*tab("sound"))
settle()
check("the tab opens it too", state()["page"] == "sound", state()["page"])
island("close")
settle()

island("volume", "50")
time.sleep(0.5)
picture("headphones", "560,0 320x60")
symbol = pixels(575, 8, 50, 24)
island("output", "speaker")
until(lambda: in_use() == "speaker")
time.sleep(0.4)
island("volume", "50")
time.sleep(0.5)
picture("speaker", "560,0 320x60")
check("the volume says where it goes", symbol != pixels(575, 8, 50, 24))

stream.kill()
server.kill()
check("no sound server, nothing to choose", until(lambda: island("output").startswith("error")), island("output"))
process.terminate()
finish()
