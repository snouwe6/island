"""Who uses the microphone, the camera, or sees the screen.

    tests/run python3 tests/watched.py target/release/island [FOLDER FOR PICTURES]

The microphone is a real recording from a sound server of the test's own, the cameras are plain files, and
`shares.py` plays PipeWire.
"""
import pathlib

from helpers import *
from shares import DEVICE, IDLE, LINK, NODE, RUNNING, Shares

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
BOX = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
SETTINGS = BOX / "config/island/config.toml"
SETTINGS.parent.mkdir(parents=True, exist_ok=True)
(BOX / "cameras").mkdir()
for n in range(2):
    (BOX / f"cameras/video{n}").write_text("")
os.environ["ISLAND_CAMERAS"] = str(BOX / "cameras")


def now():
    return island("watched").splitlines()


def says(*lines, seconds=3):
    end = time.time() + seconds
    while (said := now()) != list(lines) and time.time() < end:
        time.sleep(0.05)
    return said == list(lines)


def record(source, *more):
    return subprocess.Popen(["parec", "--client-name=Meeting", "--device=" + source, *more], stdout=subprocess.DEVNULL)


def hold(camera, seconds=60):
    """A program that has this camera open."""
    return subprocess.Popen(["sleep", str(seconds)], stdin=open(BOX / "cameras" / camera))


def end(process):
    process.kill()
    process.wait()


server = start_sound()
run("pactl", "load-module", "module-null-sink", "media.class=Audio/Source/Virtual", "sink_name=unused")
run("pactl", "load-module", "module-pipe-source", "source_name=microphone", f"file={BOX}/voice")
shares = Shares()
process = start_island()
check("nobody listens, nobody watches", says("nobody"), now())

one = record("microphone")
check("a recording is a microphone in use", says("microphone: Meeting"), now())
two = record("microphone")
time.sleep(0.4)
check("one program counts once", now() == ["microphone: Meeting"], now())
end(one), end(two)
check("until it stops", says("nobody"), now())
one = record("speaker.monitor")
time.sleep(0.6)
check("recording the speakers is no microphone", now() == ["nobody"], now())
end(one)

one = hold("video0")
check("an open camera is in use", says("camera: sleep"), now())
end(one)
check("until it is closed", says("nobody"), now())
for _ in range(5):
    open(BOX / "cameras/video1").close()
seen = [now() for _ in range(12) if not time.sleep(0.05)]
check("a program that only lists the cameras does not blink", all(s == ["nobody"] for s in seen), seen)
(BOX / "cameras/video7").write_text("")
time.sleep(0.3)
one = hold("video7")
check("a camera that came later counts", says("camera: sleep"), now())
end(one)
says("nobody")

missed = []
for wait in range(290, 306):  # it looks 300 ms after the first news, just when the camera is handed to a child
    open(BOX / "cameras/video0").close()
    time.sleep(wait / 1000)
    one = hold("video0")
    if not says("camera: sleep", seconds=1):
        missed.append((wait, now()))
    end(one)
    says("nobody")
check("a camera handed over at the worst moment is not missed", not missed, missed)

check("it answers when PipeWire asks whether it is there", (0, 3, [0, 77]) in shares.said, shares.said[:6])
shares.add(40, NODE, node_name="screen", media_class="Video/Source")
shares.add(50, NODE, node_name="call", media_class="Stream/Input/Video", application_name="Browser",
           application_process_id=str(os.getpid()))
shares.add(60, LINK, link_output_node="40", link_input_node="50")
time.sleep(0.3)
check("a stream that does not run shows nobody anything", now() == ["nobody"], now())
shares.set(50, RUNNING)
check("the screen is shared", says("screen: Browser"), now())
shares.set(50, IDLE)
check("a pause ends it", says("nobody"), now())
shares.set(50, RUNNING)
says("screen: Browser")
shares.remove(60)
check("and so does taking the line away", says("nobody"), now())
shares.add(41, DEVICE, device_api="v4l2")
shares.add(42, NODE, node_name="webcam", media_class="Video/Source", device_id="41")
shares.add(61, LINK, link_output_node="42", link_input_node="50")
check("the same from a camera is a camera", says("camera: Browser"), now())
one = record("microphone")
check("all at once", says("microphone: Meeting", "camera: Browser"), now())
shares.remove(50)
check("a program that is gone uses nothing", says("microphone: Meeting"), now())

shares.stop()
shares = Shares()
shares.add(1, NODE, node_name="screen", media_class="Video/Source")
shares.add(2, NODE, node_name="call", media_class="Stream/Input/Video", application_name="Other")
shares.states[2] = RUNNING
shares.add(3, LINK, link_output_node="1", link_input_node="2")
check("PipeWire may restart", says("microphone: Meeting", "screen: Other", seconds=6), now())
shares.send(2, 0, b"\xff" * 40)
shares.send(2, 0, b"\x08\0\0\0\x0e\0\0\0\xff\xff\xff\x7f\x08\0\0\0")
time.sleep(0.3)
check("nonsense is no reason to fall over", now() == ["microphone: Meeting", "screen: Other"], now())
s = state()["watched"]
check("the state says what, but not who", s == ["microphone", "screen"], s)

used = processor_time(process)
time.sleep(3)
check("it costs nothing while nothing changes", processor_time(process) - used <= 20, processor_time(process) - used)
end(server)
check("without a sound server the rest goes on", says("screen: Other"), now())
end(one)
process.terminate()
finish()
