"""Notifications arrive over the bus: numbers, versions, answers, and senders that do not behave.

    tests/run python3 tests/letters.py target/release/island
"""
import pathlib

from helpers import *

start_bus()
from sender import *  # noqa: E402  (it needs the bus)


def now():
    time.sleep(0.15)
    return state()["notifications"]


other = Sender("Other server")
check("another server was first", other.own())
process = start_island()
check("the island waits in line", now()["ours"] is False)
island("notifications", "open")
time.sleep(0.3)
check("and its list says so", state()["found"][1] == "Another program receives them", state()["found"])
island("close")
other.disown()
check("and takes over when it goes", now()["ours"] is True)

a, b = Sender("A"), Sender("B")
info = a.ask("GetServerInformation")
check("it says who it is", info[0] == "island" and info[3] == "1.3", info)
can = a.ask("GetCapabilities")[0]
check("and what it can do", set(can) == {"actions", "body", "icon-static", "persistence"}, can)

one = a.send("Hello")
two = b.send("There")
check("every message has a number", 0 < one < two, (one, two))
check("all of them are kept", now()["kept"] == [two, one], now())
check("a new version keeps the number", a.send("Hello again", replaces=one) == one and len(now()["kept"]) == 2)
check("but not somebody else's", a.send("Mine", replaces=two) not in (one, two) and two in now()["kept"])
check("an unknown number gives a new one", a.send("Old", replaces=9999) not in (0, 9999))

# A script sends each version with a new notify-send. Then the name has to do.
script = Sender("script")
first = script.send("Volume 10")
script.leave()
time.sleep(0.2)
again = Sender("script")
check("a script may go on with its own", again.send("Volume 20", replaces=first) == first, first)
check("another program may not", b.send("Mine", replaces=first) != first)

# Closing.
check("a sender takes its message back", a.ask("CloseNotification", "u", one) == [], one)
time.sleep(0.1)
check("and hears about it", a.heard == [("NotificationClosed", one, 3)], a.heard)
check("nobody else does", b.heard == [], b.heard)
check("a foreign one stays", isinstance(b.ask("CloseNotification", "u", first), str) and first in now()["kept"])
check("one that is gone is an error", isinstance(a.ask("CloseNotification", "u", one), str))
check("nonsense is one too", isinstance(a.ask("NoSuchThing"), str))

# Answers go to the one who asked.
question = a.send("Really?", actions=["yes", "Yes", "no", "No"], expire=0)
a.heard.clear()
check("a button is pressed", island("notifications", "press", str(question), "yes") == "ok")
time.sleep(0.1)
check("its sender hears it, then the end",
      a.heard == [("ActionInvoked", question, "yes"), ("NotificationClosed", question, 2)], a.heard)
check("nobody else hears it", b.heard == [], b.heard)

# Senders that do not behave.
before = own_memory(process)


def flood():
    """Ten megabytes of text, a large picture and a hundred small ones."""
    a.send("x" * 5_000_000, "<b>y</b>" * 500_000, icon="z" * 1_000_000)
    a.send("Picture", image_data=picture(1024, 1024))
    for n in range(100):
        a.send(f"Small {n}")
    time.sleep(0.2)


many = a.send("x" * 5_000_000, "<b>y</b>" * 500_000, icon="z" * 1_000_000)
check("ten megabytes of text", many in now()["kept"])
size = 1024
check("a large picture", a.send("Picture", image_data=picture(size, size)) in now()["pictures"], now())
for name, hint in [
    ("no rows", picture(100_000, 100_000, stride=0, data=b"1234")), ("too little", picture(64, 64, data=b"12")),
    ("a negative size", picture(-5, 5, stride=20, data=b"12")), ("no picture", Variant("s", "hello")),
    ("an empty one", picture(0, 0, data=b"")),
]:
    number = a.send(name, image_data=hint)
    check(f"a picture with {name}: only the text", number in now()["kept"] and number not in now()["pictures"])
check("a wrong kind of urgency", a.send("Odd", urgency=Variant("s", "critical")) in now()["kept"])
check("three words for the buttons", a.send("Odd", actions=["a", "A", "b"]) in now()["kept"])
check("a question about nothing", isinstance(a.ask("Notify", "s", "only this"), str))
start = time.time()
for n in range(300):
    last = a.send(f"Number {n}")
check("three hundred at once", now()["kept"][0] == last and len(now()["kept"]) == 100, time.time() - start)
check("only a few wait", now()["waiting"] <= 3, now())
# The library that reads the bus keeps room for the largest message so far (10 MB here), and nothing else.
once = own_memory(process)
check("only that one message's room stays", once - before < 12, f"{before} -> {once} MB")
for _ in range(3):
    flood()
check("and no more the next times", own_memory(process) - once < 1, f"{once} -> {own_memory(process)} MB")

# Pictures: only the ones in the list are kept, and those small.
island("notifications", "clear")
time.sleep(0.2)
empty = own_memory(process)
for n in range(500):
    a.send(f"Photo {n}", image_data=picture(256, 256))
full = own_memory(process)
check("a hundred pictures of 96 points are 4 MB", len(now()["pictures"]) == 100 and full - empty < 6, f"{empty} -> {full} MB")
island("notifications", "clear")
time.sleep(0.3)
check("cleared, their room is free again", own_memory(process) - empty < 2, f"{full} -> {own_memory(process)} MB")

a.leave()
last = b.send("Still here")
time.sleep(0.2)
b.heard.clear()
check("clear them", island("notifications", "clear") == "ok" and now()["kept"] == [])
check("a sender that is still there hears it", b.heard == [("NotificationClosed", last, 2)], b.heard)

# In the settings.
settings = pathlib.Path(os.environ["XDG_RUNTIME_DIR"]) / "config/island/config.toml"
settings.write_text("[notifications]\nenabled = false\n")
time.sleep(0.5)
check("switched off, the name is free", other.own() and now()["ours"] is False)
settings.write_text('[notifications]\nmuted = ["B"]\n')
time.sleep(0.5)
other.disown()
number = b.send("Only for the list")
check("a muted program is only in the list", number in now()["kept"] and now()["shown"] != number
      and now()["waiting"] == 0, now())
island("quit")
process.wait(3)
check("the island goes, the name is free", other.own())
finish()
