"""Music: beside the time while it plays, and the player on the panel.

    tests/run python3 tests/music.py target/release/island [FOLDER FOR PICTURES]

The player, the sound and the cover are the test's own.
"""
import math
import pathlib
import struct
import wave
import zlib

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
BOX = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
SETTINGS = BOX / "config/island/config.toml"
SHORT = "[music]\npaused_seconds = 1.5\n"
MIDDLE, TOP = 720, 6


def picture(name, area="520,0 400x110", scale="3"):
    if PICTURES:
        run("grim", "-s", scale, "-g", area, f"{PICTURES}/{name}.png")


def music():
    return state()["music"] or {}


def settings(text):
    SETTINGS.write_text(text)
    time.sleep(0.4)


def draw_cover(path, light):
    """A small PNG with two colours."""
    rows = b"".join(b"\0" + bytes(c for x in range(96) for c in
                    ((240, light, 60) if (x - 60) ** 2 + (y - 40) ** 2 < 900 else (40, 30, light)))
                    for y in range(96))
    piece = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + piece(b"IHDR", struct.pack(">IIBBBBB", 96, 96, 8, 2, 0, 0, 0))
                     + piece(b"IDAT", zlib.compress(rows)) + piece(b"IEND", b""))


def write_song(path, seconds=40):
    """A beat, a bass line and something high, so every bar has work."""
    with wave.open(str(path), "wb") as out:
        out.setnchannels(1), out.setsampwidth(2), out.setframerate(22050)
        samples = []
        for n in range(22050 * seconds):
            t = n / 22050
            beat, half = t % 0.5, t % 0.25
            s = math.sin(6.283 * 60 * t) * math.exp(-beat * 9) * 0.5
            s += math.sin(6.283 * (220 + 110 * (int(t * 2) % 3)) * t) * 0.2 * (1 - beat)
            s += math.sin(6.283 * 1300 * t) * 0.12 * math.exp(-((t + 0.25) % 0.75) * 6)
            s += math.sin(6.283 * 6000 * t) * 0.1 * math.exp(-half * 30)
            samples.append(int(max(-1, min(1, s)) * 32000))
        out.writeframes(struct.pack(f"<{len(samples)}h", *samples))


write_song(BOX / "song.wav")
draw_cover(BOX / "one.png", 120)
draw_cover(BOX / "two one.png", 200)
SETTINGS.parent.mkdir(parents=True, exist_ok=True)
SETTINGS.write_text(SHORT)
start_bus()
start_sound()
player = StandIn("standin.instance7")
process = start_island()
time.sleep(1.2)  # the sound server's first words
SONG = {"status": "Playing", "title": "A Song With A Rather Long Name For This Place", "artist": "Somebody",
        "length": 200, "position": 60, "cover": f"file://{BOX}/one.png"}

check("nothing plays, nothing shows", (state()["width"], state()["bars"]) == (84, None), state()["width"])
check("and it says so", island("music").startswith("error"), island("music"))
point(200, 600)

player.say(**SONG)
time.sleep(0.7)
now = state()
check("it plays: the clock makes room", (now["width"], now["height"]) == (136, 32), (now["width"], now["height"]))
check("it knows the player", music()["player"] == "standin" and music()["length"] == 200, music().get("player"))
check("the cover is there", now["cover"])
check("silence: the bars stand still", now["bars"] == [0, 0, 0, 0], now["bars"])
sound = subprocess.Popen(["paplay", "--device=speaker", str(BOX / "song.wav")])
time.sleep(1.5)
seen = [state()["bars"] for _ in range(12) if not time.sleep(0.05)]
spread = [max(s[n] for s in seen) - min(s[n] for s in seen) for n in range(4)]
check("sound: every bar moves", all(s > 0.15 for s in spread), [round(s, 2) for s in spread])
picture("playing")
used, frames = processor_time(process), state()["drawn"]
time.sleep(4)
cost = (processor_time(process) - used) / 40
check("moving bars cost little", cost < 4, f"{cost:.1f} % of one core, {(state()['drawn'] - frames) / 4:.0f} pictures a second")
print("    memory", memory(process), "MB, late", state()["late"])
check("small", memory(process) < 16, memory(process))

# Messages have their place between the cover and the bars.
island("volume", "+5")
time.sleep(0.6)
check("the volume takes its place", state()["width"] == 280, state()["width"])
picture("volume")
time.sleep(1.8)
check("and gives it back", state()["width"] == 136, state()["width"])

# Two fingers.
player.told()
point(MIDDLE, TOP + 16)
volume = state()["volume"]  # asking for it with `volume` would show the bar, and the click below is for the clock
scroll(-12, 12, sideways=True)
time.sleep(0.5)
first = player.told()
scroll(12, 12, sideways=True)
time.sleep(0.5)
check("one song at a time, both ways", sorted(first + player.told()) == ["Next", "Previous"], first)
check("the volume did not move", state()["volume"] == volume, (volume, state()["volume"]))

# The panel.
height = state()["height"]
click(MIDDLE, TOP + 16)
time.sleep(0.8)
check("the programs are as without music", state()["open"] == 1 and state()["height"] == 448, state()["height"])
click(*tab("sound"))
time.sleep(0.4)
now = state()
check("the player has a page, the panel stays", (now["page"], now["height"]) == ("sound", 448), now["height"])
check("no listening when no bar is seen", now["bars"] is None, now["bars"])
picture("panel", "440,0 560x480", "2")
seen = colour(int(MIDDLE - 260 + 16 + 10 + 34), int(TOP + 146 + 10 + 24))  # the circle on the cover
check("the cover is seen on the panel", seen[0] > 200 > 170 > seen[1] > 90 > seen[2], seen)
run("wlrctl", "pointer", "move", "-4000", "-4000")
point(MIDDLE, TOP + 60)
time.sleep(0.4)
check("the pointer came back in time, the panel stays", state()["open"] == 1, state()["open"])
left, top, tall = MIDDLE - now["width"] / 2, TOP, now["height"]
player.told()
buttons = {}
for x in range(int(left + now["width"] - 150), int(left + now["width"] - 10), 19):
    click(x, top + 146 + 38)
    time.sleep(0.12)
    for word in player.told():
        buttons[word] = x
check("three buttons work", list(buttons) == ["Previous", "PlayPause", "Next"], buttons)
if music().get("playing") is False:
    island("music", "play")

time.sleep(1.2)  # the button springs back
frames, minute = state()["drawn"], time.time() // 60
time.sleep(10)  # long enough for the player to be asked twice where it is: that draws nothing
drawn = state()["drawn"] - frames - (time.time() // 60 != minute)
check("the time counts once a second, and nothing else draws", 9 <= drawn <= 11, drawn)

# Jumping.
player.told()
check("jump", island("music", "jump", "100") == "ok" and 99.5 < music()["position"] < 102, music()["position"])
time.sleep(0.3)
check("the player was told", player.told() == ["SetPosition /song/1 100"])
island("music", "jump", "+10")
time.sleep(0.6)
check("jump from here", 110 < music()["position"] < 113, music()["position"])
island("music", "jump", "9999")
time.sleep(0.3)
check("never the very end", 198.5 < music()["position"] <= 200, music()["position"])
check("nonsense", island("music", "dance").startswith("error") and island("music", "jump", "x").startswith("error"))

# What real players get wrong.
player.say(position=50, seeked=50)
player.say(position=0, seeked=120, obeys=False)
time.sleep(0.3)
check("says 0, but announces 120", 119 < music()["position"] < 122, music()["position"])
player.told()
island("music", "pause")
time.sleep(0.6)
check("a pause shows at once", music()["playing"] is False)
time.sleep(1.8)
check("not done after all: show how it is", music()["playing"] is True)
player.say(obeys=True, title="", artist="", cover="", length=0)
check("no title for a moment is the gap between songs", music().get("title", "").startswith("A Song"))
player.say(**{**SONG, "id": 2, "title": "Two", "cover": f"file://{BOX}/two%20one.png", "position": 0})
time.sleep(0.4)
check("the next song", music()["title"] == "Two" and state()["cover"] and music()["position"] < 3, music()["position"])
player.say(length=0, id=3, title="Radio", position=5)
time.sleep(0.3)
picture("radio", "440,0 560x480", "2")
check("no length, no jumping", music()["length"] is None)

# Leaving while the panel is open must not move it.
player.quit()
time.sleep(0.5)
check("the player left, the panel stays", (state()["music"], state()["height"]) == (None, tall), state()["height"])
picture("gone", "440,0 560x480", "2")
island("close")
point(200, 600)
time.sleep(0.8)
check("the clock is plain again", state()["width"] == 84, state()["width"])
island("open")
time.sleep(0.8)
check("the panel is as before music", state()["height"] == tall, state()["height"])
island("close")
time.sleep(0.6)

# Two players, and a pause.
one, two = StandIn("one"), StandIn("two")
one.say(**SONG)
two.say(**{**SONG, "title": "Other"})
check("the one that started last", music()["player"] == "two", music()["player"])
two.say(status="Paused")
check("one that plays goes first", music()["player"] == "one", music()["player"])
settings(SHORT + 'ignore = ["one"]\n')
check("left out", music()["player"] == "two", music()["player"])
settings(SHORT)
one.say(status="Paused")
time.sleep(0.6)
check("a pause stays a moment", state()["width"] == 136 and state()["bars"] is None, state()["width"])
picture("paused")
time.sleep(1.5)
check("and then leaves the clock", state()["width"] == 84, state()["width"])
used, frames = processor_time(process), state()["drawn"]
time.sleep(3)
check("nothing happens at rest", processor_time(process) - used <= 10 and state()["drawn"] - frames <= 1)

# Settings.
one.say(status="Playing")
settings(SHORT + "bars = false\n")
time.sleep(0.4)
check("without listening", state()["width"] == 136 and state()["bars"] is None)
settings(SHORT + "closed = false\n")
time.sleep(0.5)
check("not beside the clock", state()["width"] == 84, state()["width"])
settings("[music]\nclosed = false\npanel = false\n")
check("switched off", state()["music"] is None, state()["music"])
settings('[messages]\nstyle = "card"\n')
time.sleep(0.8)
island("volume", "50")
time.sleep(0.6)
picture("card")
check("a card leaves the cover alone", state()["width"] > 200 and state()["height"] > 60, state()["width"])
check("still small", memory(process) < 16, memory(process))
check("smooth", state()["late"] <= 2, state()["late"])
sound.kill()
island("quit")
process.wait(3)
finish()
