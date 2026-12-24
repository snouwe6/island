"""Bluetooth, with a stand-in for BlueZ (`devices.py`) on a bus of the test's own.

    tests/run python3 tests/bluetooth.py target/release/island
"""
from helpers import *

system = start_system_bus()
bluez = subprocess.Popen([sys.executable, os.path.join(os.path.dirname(__file__), "devices.py")],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
atexit.register(bluez.kill)
bluez.stdout.readline()  # ready
os.set_blocking(bluez.stdout.fileno(), False)


def told():
    return (bluez.stdout.buffer.read() or b"").decode().split("\n")[:-1]


def says(words, seconds=3):
    """Wait until the island says this."""
    end = time.time() + seconds
    while words not in (now := island("bluetooth")) and time.time() < end:
        time.sleep(0.05)
    return words in now


process = start_island()
island("bluetooth")
check("the radio is on", says("bluetooth on"))
check("paired devices, with their battery", says("Headset (paired, 85%)") and says("Old Mouse (paired)"), island("bluetooth"))
check("others only when somebody looks", "Speaker" not in island("bluetooth") and told() == [])
island("bluetooth", "look")
check("then they show", says("Speaker (new)"))
check("nameless ones never", "00-00" not in island("bluetooth"))
check("and it searches", told() == ["search"])

island("bluetooth", "connect", "Headset")
check("busy meanwhile", says("busy: 00:00:00:00:00:01"))
check("connected", says("Headset (connected, 85%)"))
time.sleep(0.4)
words = told()
check("trusted first, no search meanwhile", words == ["trust Headset", "connect Headset", "no search", "search"], words)
island("bluetooth", "connect", "Old Mouse")
check("a reason for people", says("failed: Old Mouse, it is off or too far away"), island("bluetooth"))
island("bluetooth", "disconnect", "Headset")
check("disconnected", says("Headset (paired, 85%)"))
time.sleep(0.4)
told()

island("bluetooth", "connect", "Speaker")
check("the number is shown, with its zeros", says("show 004711?"), island("bluetooth"))
island("bluetooth", "no")
check("no is no", says("failed: Speaker, it said no"), island("bluetooth"))
time.sleep(0.4)
words = told()
check("the agent is gone again", words[-2:] == ["no agent", "search"], words)
island("bluetooth", "connect", "Speaker")
says("show 004711?")
island("bluetooth", "yes")
check("paired, trusted, connected", says("Speaker (connected)"), island("bluetooth"))
time.sleep(0.4)
words = told()
check("in that order", [w for w in words if "Speaker" in w] == ["pair Speaker", "trust Speaker", "connect Speaker"], words)
check("yes without a question is nothing", island("bluetooth", "yes").startswith("error"))
bluez.stdin.write("stranger\n")
bluez.stdin.flush()
time.sleep(0.5)
words = told()
check("a question nobody expects gets a no", words == ["stranger no"], words)

island("bluetooth", "look", "off")
island("bluetooth", "off")
check("off", says("bluetooth off"))
used = processor_time(process)
time.sleep(3)
check("it rests", processor_time(process) - used <= 10)
bluez.kill()
check("without BlueZ there is none", says("bluetooth not there", 5), island("bluetooth"))
check("the island goes on", state()["open"] == 0)
island("quit")
finish()
