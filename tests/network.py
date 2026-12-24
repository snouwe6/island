"""Wi-Fi, with python-dbusmock's stand-in for NetworkManager on a bus of the test's own.

    tests/run python3 tests/network.py target/release/island
"""
from helpers import *

import dbus

NM, PSK, MOCK = "org.freedesktop.NetworkManager", 0x100, "org.freedesktop.DBus.Mock"
system = start_system_bus()
bus = dbus.bus.BusConnection(os.environ["DBUS_SYSTEM_BUS_ADDRESS"])


def start_manager():
    """The stand-in for NetworkManager, and the object that fills it."""
    new = subprocess.Popen([sys.executable, "-m", "dbusmock", "--system", "--template", "networkmanager"],
                           stdout=subprocess.DEVNULL)
    atexit.register(new.kill)
    for _ in range(100):
        if bus.name_has_owner(NM):
            break
        time.sleep(0.05)
    return new, bus.get_object(NM, "/org/freedesktop/NetworkManager")


mock, manager = start_manager()
make = dbus.Interface(manager, "org.freedesktop.DBus.Mock")


def says(words, seconds=3):
    """Wait until the island says this."""
    end = time.time() + seconds
    while words not in (now := island("wifi")) and time.time() < end:
        time.sleep(0.05)
    return words in now


def until_gone(words, seconds=3):
    end = time.time() + seconds
    while words in (now := island("wifi")) and time.time() < end:
        time.sleep(0.05)
    return words not in now


def calls(name):
    return manager.GetMethodCalls(name, dbus_interface="org.freedesktop.DBus.Mock")


card = make.AddWiFiDevice("card", "wlan0", 30)
for name, ssid, strength, lock in [("home", "Home", 60, PSK), ("home2", "Home", 80, PSK), ("twin", "Home", 95, 0),
                                   ("cafe", "Cafe One", 40, 0), ("work", "Work", 30, 0x200), ("zoe", "Zoë", 20, PSK)]:
    make.AddAccessPoint(card, name, ssid, "00:00:00:00:00:01", 2, 2425, 5400, strength, dbus.UInt32(lock))

process = start_island()
island("wifi")
check("the radio is on", says("wi-fi on"))
check("one row for a name and a lock", says(" 80% Home (password)") and island("wifi").count("Home") == 2, island("wifi"))
check("an open twin apart", " 95% Home (open)" in island("wifi"))
check("names in any language", " 20% Zoë (password)" in island("wifi"))

island("wifi", "join", "Cafe One")
check("an open one is joined", says("connected: Cafe One 40%"), island("wifi"))
check("and known now", says("Cafe One (open, known)"), island("wifi"))
check("others can't be set up here", island("wifi", "join", "Work") == "ok" and says("failed: Work, this kind has to be"))

# The first Home in the list is the open one with the strongest signal; the locked one is asked for by turning
# the twin off.
make.RemoveAccessPoint(card, "/org/freedesktop/NetworkManager/AccessPoint/twin")
time.sleep(0.5)
island("wifi", "look")
time.sleep(0.5)
island("wifi", "join", "Home")
check("a locked one asks", says("needs a password: Home"), island("wifi"))
before = len(calls("AddAndActivateConnection"))


def password(text):
    return subprocess.run([ISLAND, "msg", "wifi", "password"], input=text + "\n", capture_output=True, text=True).stdout.strip()


# NetworkManager tries, and the password is wrong.
PATH = "/org/freedesktop/NetworkManager"
root = dbus.Interface(bus.get_object(NM, "/org/freedesktop"), "org.freedesktop.DBus.Mock")
nothing = dbus.Dictionary({}, signature="sv")
root.AddObject(f"{PATH}/ActiveConnection/77", f"{NM}.Connection.Active",
               {"State": dbus.UInt32(1), "Id": "Home", "Type": "802-11-wireless"}, dbus.Array([], signature="(ssss)"))
root.AddObject(f"{PATH}/Settings/made", f"{NM}.Settings.Connection", nothing, [("Delete", "", "", "")])
make.AddMethod(NM, "AddAndActivateConnection", "a{sa{sv}}oo", "oo",
               f"ret = (dbus.ObjectPath('{PATH}/Settings/made'), dbus.ObjectPath('{PATH}/ActiveConnection/77'))")
check("the password is passed on", password("wrong horse") == "ok" and says("joining: Home"), island("wifi"))
_, sent = calls("AddAndActivateConnection")[-1]
lock = sent[0]["802-11-wireless-security"]
check("as it should be", (lock["key-mgmt"], lock["psk"]) == ("wpa-psk", "wrong horse") and str(sent[2]).endswith("home2"),
      (dict(lock), sent[2]))
device = bus.get_object(NM, card)
device.UpdateProperties(f"{NM}.Device", {"StateReason": dbus.Struct((dbus.UInt32(120), dbus.UInt32(7)), signature="uu")},
                        dbus_interface="org.freedesktop.DBus.Mock")
bus.get_object(NM, f"{PATH}/ActiveConnection/77").UpdateProperties(
    f"{NM}.Connection.Active", {"State": dbus.UInt32(4)}, dbus_interface="org.freedesktop.DBus.Mock")
check("a wrong password is called that", says("wrong password: Home"), island("wifi"))
made = bus.get_object(NM, f"{PATH}/Settings/made")
time.sleep(0.3)
check("what was made for it is removed", len(made.GetMethodCalls("Delete", dbus_interface="org.freedesktop.DBus.Mock")) == 1)
check("the password is not kept", "wrong horse" not in island("wifi") + island("state"))

# NetworkManager is slow, and shows the new connection only after it has answered.
make.AddMethod(NM, "AddAndActivateConnection", "a{sa{sv}}oo", "oo",
               f"ret = (dbus.ObjectPath('{PATH}/Settings/made'), dbus.ObjectPath('{PATH}/ActiveConnection/78'))")
password("right horse")
time.sleep(0.6)
early = island("wifi")
root.AddObject(f"{PATH}/ActiveConnection/78", f"{NM}.Connection.Active",
               {"State": dbus.UInt32(1), "Id": "Home", "Type": "802-11-wireless"}, dbus.Array([], signature="(ssss)"))
time.sleep(0.4)
check("a slow answer is no failure", "joining: Home" in early and "failed" not in early, early)
bus.get_object(NM, f"{PATH}/ActiveConnection/78").UpdateProperties(
    f"{NM}.Connection.Active", {"State": dbus.UInt32(2)}, dbus_interface=MOCK)
check("and then it is joined", says("wi-fi on") and until_gone("joining"), island("wifi"))

scans = lambda: len(device.GetMethodCalls("RequestScan", dbus_interface="org.freedesktop.DBus.Mock"))
check("it scans while somebody looks", scans() == 1, scans())
island("wifi", "look", "off")
used = processor_time(process)
time.sleep(4)
check("and rests when nobody does", processor_time(process) - used <= 10 and scans() == 1, scans())
island("wifi", "off")
check("off", says("wi-fi off") and "(password" not in island("wifi"), island("wifi"))
check("nonsense", island("wifi", "dance").startswith("error") and island("wifi", "join", "Nowhere").startswith("error"))
mock.kill()
check("without NetworkManager there is none", says("wi-fi not there", 6), island("wifi"))

# It comes back, with the page open.
island("wifi", "look")
time.sleep(0.5)
woken = wake_ups(process, "network")
time.sleep(3)
check("nobody asks for it again and again", wake_ups(process, "network") - woken <= 1, wake_ups(process, "network") - woken)
mock, manager = start_manager()
make = dbus.Interface(manager, "org.freedesktop.DBus.Mock")
card = make.AddWiFiDevice("card", "wlan0", 30)
make.AddAccessPoint(card, "home", "Home", "00:00:00:00:00:01", 2, 2425, 5400, 60, dbus.UInt32(PSK))
check("it is back at once", says("60% Home (password)", 1.5), island("wifi"))
device = bus.get_object(NM, card)
time.sleep(0.5)
check("and it still scans", scans() == 1, scans())
check("the island goes on", state()["open"] == 0)
island("quit")
finish()
