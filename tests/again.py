"""One keyboard, two islands after each other, as on a real laptop after a restart of the island.

    tests/run python3 tests/again.py target/release/island

All programs share the reading position of the keyboard's layout. An island that reads it from
there, not from the start, finds nothing the second time, and then typing does nothing.
"""
import subprocess
import time

from helpers import *

# It types ab after 3 seconds, cd after 6 and ef after 8.
typing = ["-s", "3000", "ab", "-s", "3000", "cd", "-s", "2000", "ef", "-s", "2000"]
keyboard = subprocess.Popen(["wtype", "-k", "Shift_L", *typing, "-k", "Shift_L"])
start = time.time()


def wait_until(seconds):
    time.sleep(max(0, start + seconds - time.time()))


time.sleep(0.3)
process = start_island()
island("open")
wait_until(3.6)
check("the first island hears the keyboard", state()["query"] == "ab", state()["query"])
island("quit")
process.wait(3)

process = start_island()
island("open")
wait_until(6.6)
check("a second island hears the same keyboard", state()["query"] == "cd", state()["query"])
click(720, 116)
wait_until(8.8)
check("typing works after a click in the search field", state()["query"].endswith("ef"), state()["query"])
island("quit")
keyboard.terminate()
finish()
