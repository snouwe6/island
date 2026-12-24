"""Keyboards and pointers that come and go while the island runs: every click and key counts once.

    tests/run python3 tests/seat.py target/release/island
"""
from helpers import *

start_bus()
os.environ["XDG_DATA_HOME"] = own_programs()
process = start_island()
player = StandIn("one")
player.say(status="Playing", title="A Song", length=200)
first = start_keyboard()
time.sleep(0.3)
second = start_keyboard()  # and each `click` and `key` below brings a device of its own
time.sleep(0.3)
island("place", "top")

island("page", "sound")
time.sleep(0.6)
click(899, 190)
time.sleep(0.4)
told = player.told()
check("one click is one click", told == ["PlayPause"], told)
key("pro")
time.sleep(0.3)
check("one letter is one letter", state()["query"] == "pro", state()["query"])

for device in (first, second):
    device.terminate()
    device.wait()
time.sleep(0.4)
third = start_keyboard()
time.sleep(0.4)
if state()["open"] < 0.5:
    island("page", "sound")
    time.sleep(0.6)
player.told()
click(899, 190)
time.sleep(0.4)
told = player.told()
check("also after all of them were gone", told == ["PlayPause"], told)
before = state()["query"]
key("x")
time.sleep(0.3)
check("and typing goes on", state()["query"] == before + "x", state()["query"])
third.terminate()
island("quit")
process.wait(3)
finish()
