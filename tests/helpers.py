"""What the tests share: calling the island, pressing keys, moving the pointer, checking.

The tests run in the hidden Umbriel that `tests/run` starts, never on the real screen.
"""
import atexit
import json
import os
import subprocess
import sys
import time

ISLAND = os.path.abspath(sys.argv[1])

_failed = []


def run(*command):
    return subprocess.run(command, capture_output=True, text=True).stdout.strip()


def island(*words):
    """Call one of the island's functions."""
    return run(ISLAND, "msg", *words)


def state():
    return json.loads(island("state"))


def start_island(**environment):
    process = subprocess.Popen([ISLAND], env={**os.environ, **environment})
    time.sleep(0.7)
    return process


def start_window():
    quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
    return subprocess.Popen(["alacritty", "--config-file", "/dev/null", "-e", "sleep", "60"], **quiet)


def start_sound():
    """A sound server of its own, with two outputs that lead nowhere. It never opens real hardware."""
    outputs = [f"--load=module-null-sink sink_name={name}" for name in ("speaker", "headphones")]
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


def start_keyboard():
    """A hidden Umbriel has no keyboard, and without one nobody can have it. This one does nothing."""
    return subprocess.Popen(["wtype", "-s", "55000", "-k", "Shift_L"])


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


def scroll(by, times):
    """Two fingers, in small movements like a touchpad's."""
    for _ in range(times):
        run("wlrctl", "pointer", "scroll", str(by), "0")


def memory(process):
    """MB, with shared memory split between its users."""
    for line in open(f"/proc/{process.pid}/smaps_rollup"):
        if line.startswith("Pss:"):
            return round(int(line.split()[1]) / 1024, 1)


def processor_time(process):
    """Milliseconds used since it started."""
    numbers = open(f"/proc/{process.pid}/stat").read().rsplit(")", 1)[1].split()
    return (int(numbers[11]) + int(numbers[12])) * 10
