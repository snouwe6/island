"""The pages for networks and Bluetooth, used like a person would, with stand-ins for both services.

    tests/run python3 tests/pages.py target/release/island [FOLDER FOR PICTURES]
"""
from helpers import *

import dbus

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
NM, MOCK, PATH = "org.freedesktop.NetworkManager", "org.freedesktop.DBus.Mock", "/org/freedesktop/NetworkManager"
LEFT, TOP = 720 - 260, 6
system = start_system_bus()
mock = subprocess.Popen([sys.executable, "-m", "dbusmock", "--system", "--template", "networkmanager"],
                        stdout=subprocess.DEVNULL)
atexit.register(mock.kill)
bluez = subprocess.Popen([sys.executable, os.path.join(os.path.dirname(__file__), "devices.py")],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
atexit.register(bluez.kill)
bluez.stdout.readline()  # ready
bus = dbus.bus.BusConnection(os.environ["DBUS_SYSTEM_BUS_ADDRESS"])
while not bus.name_has_owner(NM):
    time.sleep(0.05)
manager = bus.get_object(NM, PATH)
make = dbus.Interface(manager, MOCK)
card = make.AddWiFiDevice("card", "wlan0", 30)
for name, ssid, strength, lock in [("home", "Home", 90, 0x100), ("cafe", "Cafe One", 60, 0), ("work", "Work", 25, 0x200)] + [
        (f"n{n}", f"Neighbour {n}", 24 - n, 0x100) for n in range(8)]:
    make.AddAccessPoint(card, name, ssid, "00:00:00:00:00:01", 2, 2425, 5400, strength, dbus.UInt32(lock))


def until(what, seconds=3):
    end = time.time() + seconds
    while not what(state()) and time.time() < end:
        time.sleep(0.05)
    return what(state())


def picture(name):
    if PICTURES:
        time.sleep(0.4)
        run("grim", "-s", "2", "-g", "440,0 560x460", f"{PICTURES}/{name}.png")


def chosen():
    now = state()
    return now["found"][now["chosen"]] if now["chosen"] < len(now["found"]) else None


def choose(name):
    for _ in range(12):
        if chosen() == name:
            return True
        key("-k", "Down")
    return False


def calls(name):
    return manager.GetMethodCalls(name, dbus_interface=MOCK)


keyboard = start_keyboard()
process = start_island(XDG_DATA_HOME=own_programs(), XDG_DATA_DIRS="/nowhere")
island("place", "top")
island("apps", "icons")
island("open")
time.sleep(0.6)
picture("programs")
click(*tab("wifi"))
check("the tab opens the page", until(lambda s: s["page"] == "network" and s["found"][:3] == ["Wi-Fi", "Home", "Cafe One"]),
      state()["found"])
check("the panel stays as it is", (state()["height"], state()["open"]) == (448, 1), state()["height"])
picture("networks")
scan = lambda: len(bus.get_object(NM, card).GetMethodCalls("RequestScan", dbus_interface=MOCK))
check("it looks around", scan() >= 1)

key("cafe")
check("typing finds a network", state()["found"] == ["Cafe One"], state()["found"])
key("-k", "Return")
check("enter joins it", until(lambda s: "connected: Cafe One" in island("wifi")))
key("-k", "Escape")
check("escape empties the search, the page stays", state()["query"] == "" and state()["page"] == "network")
check("connected ones come first", until(lambda s: s["found"][1] == "Cafe One"), state()["found"])

choose("Home")
key("-k", "Return")
check("a locked one asks for its password", until(lambda s: s["asking"] == "Home"), state()["asking"])
key("secret horse")
picture("password")
check("no state tells it", "secret" not in island("state") and state()["query"] == "")
check("the rows stay meanwhile", "Home" in state()["found"], state()["found"])
key("-k", "BackSpace")
key("e")
key("-k", "Return")
check("enter sends it", until(lambda s: len(calls("AddAndActivateConnection")) == 2 and s["asking"] is None))
sent = calls("AddAndActivateConnection")[-1][1][0]
check("complete", sent["802-11-wireless-security"]["psk"] == "secret horse", dict(sent["802-11-wireless-security"]))

make.RemoveAccessPoint(card, f"{PATH}/AccessPoint/work")
choose("Neighbour 0")
before = chosen()
make.AddAccessPoint(card, "late", "Aardvark", "00:00:00:00:00:01", 2, 2425, 5400, 85, dbus.UInt32(0))
check("news leaves the choice alone", until(lambda s: "Aardvark" in s["found"]) and chosen() == before, (before, chosen()))
key("-k", "Return")
until(lambda s: s["asking"] == "Neighbour 0")
key("abc")
key("-k", "Escape")
check("escape forgets the password only", state()["asking"] is None and state()["page"] == "network")
time.sleep(0.6)
check("and it is not asked again", state()["asking"] is None)
key("-k", "Return")
until(lambda s: s["asking"] == "Neighbour 0")
key("abc")
island("close")
time.sleep(0.6)
island("open")
time.sleep(0.6)
check("closing forgets it, and the panel begins with the programs",
      state()["asking"] is None and state()["query"] == "" and state()["page"] == "programs", state()["query"])
check("which are icons again", state()["grid"] and state()["found"][0] == "Alacritty")

key("-M", "ctrl", "-k", "b", "-m", "ctrl")
check("Ctrl+B is Bluetooth", until(lambda s: s["found"][:2] == ["Bluetooth", "Headset"]), state()["found"])
check("with new ones, because somebody looks", until(lambda s: "Speaker" in s["found"]))
picture("bluetooth")
choose("Speaker")
key("-k", "Return")
check("pairing asks, with yes and no", until(lambda s: s["found"] == ["The device shows it too", "It shows something else"]),
      state()["found"])
picture("question")
key("-k", "Return")
check("yes connects it", until(lambda s: "Speaker (connected)" in island("bluetooth")), island("bluetooth"))
choose("Old Mouse")
key("-k", "Return")
check("trouble is said at the bottom", until(lambda s: s["trouble"] == "Old Mouse: it is off or too far away"), state()["trouble"])
picture("trouble")
key("-k", "Escape")
check("escape goes back to the programs", state()["page"] == "programs" and state()["open"] == 1)

# With a finger.
tap = lambda x, y: [island("touch", *w.split()) for w in (f"d {x} {y} 1", f"m {x + 2} {y + 3} 1.05", "u 1.1")]
tap(*map(int, tab("wifi")))
check("a tap opens it too", until(lambda s: s["page"] == "network"))
time.sleep(0.4)
tap(LEFT + 200, TOP + 146 + 18)
check("a tap turns the radio off", until(lambda s: s["found"] == ["Wi-Fi"]), state()["found"])
picture("off")
tap(*map(int, tab("programs")))
check("a tap on the first tab goes back", until(lambda s: s["page"] == "programs"))
frames = state()
for _ in range(4):
    island("page", "bluetooth")
    time.sleep(0.25)
    island("page", "programs")
    time.sleep(0.25)
after = state()
check("smooth", after["late"] - frames["late"] <= 1, after["late"] - frames["late"])
check("small", memory(process) < 16, memory(process))
check("nonsense", island("page", "moon").startswith("error"))
island("quit")
keyboard.terminate()
finish()
