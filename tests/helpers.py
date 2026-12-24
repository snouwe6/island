"""What the tests share: calling the island, pressing keys, moving the pointer, checking.

The tests run in the hidden Umbriel that `tests/run` starts, never on the real screen.
"""
import atexit
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import time
import zlib

ISLAND = os.path.abspath(sys.argv[1])

_failed = []


def run(*command):
    return subprocess.run(command, capture_output=True, text=True).stdout.strip()


def island(*words):
    """Call one of the island's functions."""
    return run(ISLAND, "msg", *words)


def state():
    asked = subprocess.run([ISLAND, "msg", "state"], capture_output=True, text=True)
    if not asked.stdout.startswith("{"):
        # Say why, or nobody can find out afterwards.
        alive = run("pgrep", "-af", f"^{ISLAND}$")
        raise SystemExit(f"FAIL no answer: {asked.stdout}{asked.stderr} code {asked.returncode}, running: {alive or 'nothing'}")
    return json.loads(asked.stdout)


def start_island(**environment):
    process = subprocess.Popen([ISLAND], env={**os.environ, **environment})
    time.sleep(0.7)
    return process


def own_programs(count=30):
    """A folder with programs and icons, for XDG_DATA_HOME: a test must not depend on what is installed."""
    box = os.environ["XDG_RUNTIME_DIR"] + "/programs"
    icons = box + "/icons/hicolor/scalable/apps"
    os.makedirs(box + "/applications")
    os.makedirs(icons)
    for n in range(count):
        name = "Alacritty" if n == 0 else f"Program {n:02}"
        with open(f"{box}/applications/own{n}.desktop", "w") as f:
            f.write(f"[Desktop Entry]\nType=Application\nName={name}\nExec=true\nIcon=own{n}\n")
        with open(f"{icons}/own{n}.svg", "w") as f:
            f.write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><rect x="4" y="4" width="40" '
                    f'height="40" rx="10" fill="hsl({n * 47 % 360},60%,45%)"/><circle cx="24" cy="24" r="10" fill="#fff"/></svg>')
    return box


def start_window():
    quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
    return subprocess.Popen(["alacritty", "--config-file", "/dev/null", "-e", "sleep", "60"], **quiet)


def start_sound():
    """A sound server of its own, with two outputs that lead nowhere. It never opens real hardware."""
    outputs = [f"--load=module-null-sink sink_name={name} sink_properties=device.description={name.title()}"
               for name in ("speaker", "headphones")]
    server = subprocess.Popen(
        ["pulseaudio", "-n", "--daemonize=no", "--exit-idle-time=-1", "--use-pid-file=no", *outputs,
         "--load=module-native-protocol-unix auth-anonymous=1"],
        env={**os.environ, "PULSE_STATE_PATH": os.environ["XDG_RUNTIME_DIR"] + "/sound"},
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    atexit.register(server.kill)  # also when a test breaks off
    for _ in range(60):
        if run("pactl", "get-default-sink"):
            break
        time.sleep(0.05)
    return server


def start_bus():
    """A session bus of its own, so the players of the real one stay out of it."""
    address = "unix:path=" + os.environ["XDG_RUNTIME_DIR"] + "/bus"
    server = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--address=" + address],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    atexit.register(server.kill)
    os.environ["DBUS_SESSION_BUS_ADDRESS"] = address
    time.sleep(0.3)
    return server


def wake_ups(process, thread):
    """How often this thread of the island was woken so far."""
    for task in os.scandir(f"/proc/{process.pid}/task"):
        with open(task.path + "/comm") as name, open(task.path + "/status") as status:
            if name.read().strip() == thread:
                return int(re.search(r"^voluntary_ctxt_switches:\s*(\d+)", status.read(), re.M)[1])
    raise SystemExit(f"there is no thread {thread}")


def start_system_bus():
    """A system bus of its own. The real one has the real radios: no test may reach it."""
    path = os.environ["XDG_RUNTIME_DIR"] + "/system"
    server = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--address=unix:path=" + path],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    atexit.register(server.kill)
    os.environ["DBUS_SYSTEM_BUS_ADDRESS"] = "unix:path=" + path
    for _ in range(60):
        if os.path.exists(path):
            break
        time.sleep(0.05)
    return server


class StandIn:
    """A music player that plays nothing: `player.py`. It writes down what it is told."""

    def __init__(self, name, **about):
        """`about` is the program behind it: `identity`, `entry` (its desktop file) and `raise`."""
        self.process = subprocess.Popen(
            [sys.executable, os.path.join(os.path.dirname(__file__), "player.py"), name, json.dumps(about)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        atexit.register(self.process.kill)
        os.set_blocking(self.process.stdout.fileno(), False)
        time.sleep(0.4)

    def say(self, **changes):
        """Change properties. `seeked` announces a jump, `quiet` announces nothing."""
        print(json.dumps(changes), file=self.process.stdin, flush=True)
        time.sleep(0.25)

    def told(self):
        """What it was told since the last time."""
        return (self.process.stdout.buffer.read() or b"").decode().split("\n")[:-1]

    def quit(self):
        self.process.stdin.close()
        self.process.wait(3)


def draw_cover(path, light):
    """A small PNG with two colours."""
    rows = b"".join(b"\0" + bytes(c for x in range(96) for c in
                    ((240, light, 60) if (x - 60) ** 2 + (y - 40) ** 2 < 900 else (40, 30, light)))
                    for y in range(96))
    piece = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + piece(b"IHDR", struct.pack(">IIBBBBB", 96, 96, 8, 2, 0, 0, 0))
                     + piece(b"IDAT", zlib.compress(rows)) + piece(b"IEND", b""))


def start_keyboard():
    """A hidden Umbriel has no keyboard, and without one nobody can have it. This one does nothing."""
    # It waits, an hour at a time: wtype counts in microseconds, and 32 bits hold little more.
    keyboard = subprocess.Popen(["wtype", *["-s", "3600000"] * 12, "-k", "Shift_L"])
    atexit.register(keyboard.kill)
    return keyboard


def check(name, good, more=""):
    print("ok  " if good else "FAIL", name, more, flush=True)
    if not good:
        _failed.append(name)


def finish():
    print("ALL OK" if not _failed else "FAILED: " + "; ".join(_failed))
    sys.exit(bool(_failed))


def key(*arguments):
    """Press keys, in wtype's words: key("text"), key("-k", "Return")."""
    run("wtype", *arguments)
    time.sleep(0.08)


def point(x, y):
    """Move the pointer to this place on the screen."""
    run("wlrctl", "pointer", "move", "-4000", "-4000")
    run("wlrctl", "pointer", "move", str(x), str(y))
    time.sleep(0.2)


def click(x, y):
    point(x, y)
    run("wlrctl", "pointer", "click", "left")
    time.sleep(0.1)


def tab(name, left=460, top=6):
    """On the screen: the middle of this tab, on a panel that hangs at the top in the middle."""
    n = ["programs", "sound", "wifi", "bluetooth", "messages", "calendar", "settings"].index(name)
    return left + 16 + 488 / 7 * (n + 0.5), top + 448 - 32


def scroll(by, times, sideways=False):
    """Two fingers, in small movements like a touchpad's."""
    for _ in range(times):
        run("wlrctl", "pointer", "scroll", *(("0", str(by)) if sideways else (str(by), "0")))


def pixels(x, y, width, height):
    """This part of the screen, all from the same moment."""
    return subprocess.run(["grim", "-s", "1", "-t", "ppm", "-g", f"{x},{y} {width}x{height}", "-"],
                          capture_output=True, check=True).stdout


def colour(x, y):
    """Red, green and blue of this point on the screen."""
    picture = subprocess.run(["grim", "-s", "1", "-t", "ppm", "-g", f"{x},{y} 1x1", "-"], capture_output=True).stdout
    return tuple(picture[-3:])


def memory(process):
    """MB, with shared memory split between its users."""
    for line in open(f"/proc/{process.pid}/smaps_rollup"):
        if line.startswith("Pss:"):
            return round(int(line.split()[1]) / 1024, 1)


def own_memory(process):
    """MB that belong to it alone, for growth. Without the pieces of screen it draws on: those count for one
    or for both, depending on whether the compositor has them open at that moment. And only what it has
    written: the program's own code counts as shared while another test runs it, and as private after."""
    total, counts = 0, True
    for line in open(f"/proc/{process.pid}/smaps"):
        words = line.split()
        if not words[0].endswith(":"):
            counts = "memfd:" not in line  # the next mapping begins
        elif counts and words[0] in ("Private_Dirty:", "Swap:"):
            total += int(words[1])
    return round(total / 1024, 1)


def processor_time(process):
    """Milliseconds used since it started."""
    numbers = open(f"/proc/{process.pid}/stat").read().rsplit(")", 1)[1].split()
    return (int(numbers[11]) + int(numbers[12])) * 10


def drawn_at_rest(seconds):
    """Every picture drawn in this time, and what was different in it. A new minute may draw one."""
    def flat(values, at=""):
        parts = (flat(v, f"{at}{k}.") if isinstance(v, dict) else {at + k: v} for k, v in values.items())
        return {k: v for part in parts for k, v in part.items()}
    seen, last, end = [], flat(state()), time.time() + seconds
    minute, may = time.time() // 60, 1
    while time.time() < end:
        time.sleep(0.05)
        now = flat(state())
        if now["drawn"] != last["drawn"]:
            pictures = now["drawn"] - last["drawn"]
            if may and time.time() // 60 != minute:
                pictures, may = pictures - 1, 0
            if pictures:
                changed = {k: (last.get(k), v) for k, v in now.items() if last.get(k) != v}
                seen.append((time.strftime("%T"), changed))
        last = now
    return seen


def largest_memory(process, count=4):
    """The largest pieces of what `own_memory` counts, with their names: for the message when it grew."""
    pieces, name = {}, ""
    for line in open(f"/proc/{process.pid}/smaps"):
        words = line.split()
        if not words[0].endswith(":"):
            name = " ".join([words[0], *words[5:]])
        elif "memfd:" not in name and words[0] in ("Private_Dirty:", "Swap:"):
            pieces[name] = pieces.get(name, 0) + int(words[1])
    return [f"{size} kB {name}" for name, size in sorted(pieces.items(), key=lambda p: -p[1])[:count]]
