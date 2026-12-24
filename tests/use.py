"""Everyday use: keys, losing the keyboard, opening programs, swipes, nonsense, memory and rest.

    tests/run python3 tests/use.py target/release/island
"""
import signal
import socket
import time

from helpers import *


def umbriel_setting(name):
    return json.loads(run("umbriel", "config", "get", name))


def windows():
    return json.loads(run("umbriel", "windows", "--json"))


def swipe(fingers, step, steps):
    """Down with so many fingers, without letting go."""
    island(f"finger b {fingers}")
    for i in range(steps):
        island(f"finger u 0 {step} {1 + i * 0.008}")


own_animation = umbriel_setting("animation.windows_in")
process = start_island()
pours = [umbriel_setting(f"animation.windows_{way}")["effect"] == "pour" for way in ("in", "out")]
check("windows pour while it runs", all(pours))
keyboard = start_keyboard()
window = start_window()
time.sleep(1)
first_window = windows()[0]["id"]

island("open")
time.sleep(0.5)
check("opening takes the keyboard", state()["keyboard"])
key("alac")
time.sleep(0.2)
check("typing searches", state()["query"] == "alac" and state()["found"][:1] == ["Alacritty"], state()["query"])
key("-k", "BackSpace")
key("-k", "Escape")
check("escape empties the search first", state()["query"] == "" and state()["open"] > 0.9)
key("-k", "Escape")
time.sleep(0.5)
check("then closes", state()["open"] == 0)

island("open")
time.sleep(0.5)
run("umbriel", "msg", "window-focus", first_window)
time.sleep(0.8)
check("losing the keyboard closes it", state()["open"] == 0 and not state()["keyboard"])

before = len(windows())
island("open")
time.sleep(0.4)
key("alacritty")
key("-k", "Return")
time.sleep(1.8)
check("enter opens the program and closes the panel", len(windows()) == before + 1 and state()["open"] == 0, state()["trouble"])

swipe(4, 10, 15)
check("halfway follows the fingers", abs(state()["open"] - 0.5) < 0.03, state()["open"])
island("finger e 0 5")
time.sleep(0.6)
check("lands on one side", state()["open"] in (0, 1), state()["open"])
island("close")
time.sleep(0.5)
swipe(4, 15, 6)
island("finger e 0 1.05")
time.sleep(0.6)
check("a flick opens it", state()["open"] == 1)
island("close")
time.sleep(0.5)
swipe(3, 200, 1)
island("finger e 0 1.1")
check("three fingers are Umbriel's", state()["open"] == 0)

swipe(4, 40, 1)
for line in ("u nan nan nan", "u inf inf inf", "e 0 nan"):
    island("finger " + line)
island("close")
time.sleep(0.6)
check("nan and endless numbers cannot break a swipe", state()["open"] == 0, state()["open"])
for nonsense in ("", "   ", "open " * 400, "finger x", "finger b", "sit maybe", "tint 3", "{}"):
    island(nonsense)
island("close")
time.sleep(0.6)
check("nonsense does no harm", process.poll() is None and state()["open"] == 0)

size, frames = own_memory(process), state()
for _ in range(50):
    island("open")
    time.sleep(0.13)
    island("close")
    time.sleep(0.13)
time.sleep(1)
after = state()
shown, late = after["frames"] - frames["frames"], after["late"] - frames["late"]
check("smooth", shown > 400 and late <= shown / 100, f"{shown} pictures, {late} late")
check("memory does not grow", own_memory(process) - size < 2, f"{size} -> {own_memory(process)} MB")
used, frames = processor_time(process), state()["drawn"]
time.sleep(3)
check("rests", processor_time(process) - used <= 10 and state()["drawn"] - frames <= 1)

# The compositor hangs for a while, as it can under heavy load, and a lot is asked of the island meanwhile.
compositor = int(os.environ["UMBRIEL_PID"])
os.kill(compositor, signal.SIGSTOP)
for n in range(600):
    island("open" if n % 2 else "close")
os.kill(compositor, signal.SIGCONT)
time.sleep(1)
check("the island outlives a compositor that hangs", process.poll() is None and island("close") == "ok", process.poll())
time.sleep(0.5)

process.send_signal(signal.SIGTERM)
time.sleep(0.5)
check("stops when asked", process.poll() == 0, process.poll())
check("gives Umbriel its own animations back", umbriel_setting("animation.windows_in") == own_animation)

# Umbriel hangs, and so many wait for it that it takes no more calls. The island still stops when asked.
process = start_island()
os.kill(compositor, signal.SIGSTOP)
waiting = []
while True:
    line = socket.socket(socket.AF_UNIX)
    line.setblocking(False)
    try:
        line.connect(os.environ["UMBRIEL_SOCKET"])
    except BlockingIOError:
        break
    waiting.append(line)
process.send_signal(signal.SIGTERM)
try:
    ended = process.wait(4)
except subprocess.TimeoutExpired:
    ended = "still there"
    process.kill()
os.kill(compositor, signal.SIGCONT)
check("it stops although the compositor hangs", ended == 0, ended)
window.terminate()
keyboard.terminate()
finish()
