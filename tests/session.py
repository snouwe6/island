"""Lock, sleep, restart, shut down and log out, with a stand-in for logind on a bus of the test's own.

    tests/run python3 tests/session.py target/release/island [FOLDER FOR PICTURES]

Nothing real is ever told: logging out goes to a socket that only writes down what it hears.
"""
import socket
import threading

from helpers import *

PICTURES = sys.argv[2] if len(sys.argv) > 2 else None
ROW = 6 + 146 + 20
BOX = os.environ["XDG_RUNTIME_DIR"]
assert "island-test." in BOX and os.environ["UMBRIEL_SOCKET"].startswith(BOX + "/"), "only inside tests/run"

box = own_programs(12)
os.environ.update(XDG_DATA_HOME=box, XDG_DATA_DIRS="/nowhere")
system = start_system_bus()


def start_logind():
    new = subprocess.Popen([sys.executable, os.path.join(os.path.dirname(__file__), "logind.py")],
                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    atexit.register(new.kill)
    assert new.stdout.readline() == "ready\n"
    os.set_blocking(new.stdout.fileno(), False)
    return new


logind = start_logind()


def say(line):
    print(line, file=logind.stdin, flush=True)
    time.sleep(0.1)


def told():
    return (logind.stdout.buffer.read() or b"").decode().split("\n")[:-1]


def until(what, seconds=3):
    end = time.time() + seconds
    while not (good := what()) and time.time() < end:
        time.sleep(0.05)
    return good


def look_for(words):
    """Open the panel afresh and search. Afterwards the best one is chosen."""
    island("close")
    until(lambda: state()["open"] < 0.01)
    island("open")
    until(lambda: state()["open"] > 0.99 and state()["keyboard"])
    time.sleep(0.2)
    key(words)
    time.sleep(0.15)
    return state()["found"]


def enter(wait=0.4):
    key("-k", "Return")
    time.sleep(wait)


def picture(name):
    if PICTURES:
        run("grim", "-s", "2", "-g", "440,0 560x470", f"{PICTURES}/session-{name}.png")


process = start_island()
keyboard = start_keyboard()
island("place", "top")
point(200, 700)

check("found by name", look_for("restart") == ["Restart"], state()["found"])
for words, name in [("reboot", "Restart"), ("suspend", "Sleep"), ("poweroff", "Shut down"), ("exit", "Log out"), ("loc", "Lock")]:
    check(f"'{words}' finds it too", look_for(words)[:1] == [name], state()["found"])
check("what the computer cannot do is not there", look_for("hibernate") == [], state()["found"])
look_for("")
first = state()["found"]
key(*["-k", "Next"] * 5)
time.sleep(0.3)
check("without a search they come after all programs", not {"Lock", "Sleep", "Restart"} & set(first[:3]) and "Sleep" in state()["found"],
      (first, state()["found"]))
picture("list")

look_for("restart")
enter()
check("one Enter only asks", (told(), state()["armed"], state()["open"] > 0.99) == ([], "Restart", True), state()["armed"])
picture("again")
enter()
check("the second does it", until(lambda: told() == ["reboot"]))

look_for("shut")
key("-P", "Return", "-s", "1500", "-p", "Return")
check("a held key does not count", (told(), state()["armed"]) == ([], "Shut down"), state()["armed"])
time.sleep(4.2)
check("after a while it is forgotten", state()["armed"] is None)
enter()
check("then it asks again", (told(), state()["armed"]) == ([], "Shut down"))
key("x")
key("-k", "BackSpace")
check("going elsewhere forgets it", state()["armed"] is None and state()["found"] == ["Shut down"], state()["armed"])
click(720, ROW)
run("wlrctl", "pointer", "click", "left")
time.sleep(0.2)
check("a double click is one press", (told(), state()["armed"]) == ([], "Shut down"), state()["armed"])
time.sleep(0.4)
run("wlrctl", "pointer", "click", "left")
check("two clicks do it", until(lambda: told() == ["power off"]))
look_for("restart")
for _ in range(2):
    island("touch", "d", "720", str(ROW), "0.01")
    island("touch", "u", "0.05")
    time.sleep(0.5)
check("and two taps of a finger", told() == ["reboot"])

look_for("lock")
enter(0)
check("lock needs one", until(lambda: told() == ["lock"]))
check("the panel closes when it is locked", until(lambda: state()["open"] < 0.01), state()["trouble"])
say("locked no")
say("locks no")
look_for("lock")
enter(2.8)
check("nobody locks: it says so", "NOT locked" in (state()["trouble"] or "") and told() == ["lock"], state()["trouble"])
picture("not-locked")
look_for("sleep")
enter(2.8)
check("and does not sleep with an open screen", (told(), state()["armed"]) == (["lock"], "Sleep"), state()["trouble"])
enter()
check("unless you say so again", until(lambda: told() == ["suspend"]))
island("close")
until(lambda: state()["open"] < 0.01)
check("a key of your own can lock", island("session", "lock") == "ok")
check("and is told too when that failed", until(lambda: "NOT locked" in (state()["trouble"] or ""), 4) and until(lambda: state()["open"] > 0.99), state()["trouble"])
told()
say("locks yes")
look_for("sleep")
enter(1)
check("sleep locks first", told() == ["lock", "suspend"])
say("locked no")

say("block shutdown:sleep|Backup|copying your files")
look_for("restart")
enter()
check("who is in the way is named", "Backup is in the way: copying your files" in (state()["trouble"] or ""), state()["trouble"])
picture("blocked")
say("block ")
say("can Reboot no")
say("can Hibernate yes")
check("what is not allowed goes away", look_for("restart") == [], state()["found"])
check("what becomes possible comes", look_for("hibernate") == ["Hibernate"], state()["found"])
told()
check("a function needs no second question", island("session", "shutdown") == "ok" and until(lambda: told() == ["power off"]))
check("only what there is", island("session", "dance").startswith("error"), island("session", "dance"))

check("one letter means a program first", look_for("o")[0].startswith("Program"), state()["found"])
settings = os.environ["XDG_CONFIG_HOME"] + "/island"
os.makedirs(settings, exist_ok=True)
with open(settings + "/config.toml", "w") as f:
    f.write("[session]\nactions = false\nlock_before_sleep = false\n")
island("reload")
check("a setting takes them away", look_for("sleep") == [], state()["found"])
told()
island("session", "sleep")
check("and one sleeps without locking", until(lambda: told() == ["suspend"]))
os.remove(settings + "/config.toml")
island("reload")

if PICTURES:
    island("apps", "icons")
    look_for("o")
    picture("icons")
    island("apps", "list")
logind.kill()
logind = start_logind()
check("logind may restart", look_for("sleep") == ["Sleep"], state()["found"])
logind.kill()
system.kill()
time.sleep(0.3)
look_for("sleep")
time.sleep(0.3)
check("without logind they are gone", state()["found"] == [], state()["found"])
island("session", "lock")
check("and a lock that cannot be asked for is said", until(lambda: "NOT locked" in (state()["trouble"] or "")), state()["trouble"])

# Another island, whose Umbriel is only an ear.
island("quit")
process.wait(3)
heard = []


def ear(server):
    while True:
        caller, _ = server.accept()
        heard.append(caller.recv(4096).decode())
        caller.sendall(b'{"ok":true}\n')
        if "subscribe" not in heard[-1]:
            caller.close()


def goodbyes():
    return [json.loads(line) for line in heard if "session-quit" in line]


server = socket.socket(socket.AF_UNIX)
server.bind(BOX + "/ear")
server.listen()
threading.Thread(target=ear, args=(server,), daemon=True).start()
process = start_island(UMBRIEL_SOCKET=BOX + "/ear")
island("place", "top")
check("logging out is still there", look_for("log out") == ["Log out"], state()["found"])
enter()
check("one Enter does not log out", (state()["armed"], goodbyes()) == ("Log out", []), state()["armed"])
enter()
good = {"cmd": "action", "action": "session-quit", "skip_confirmation": True}
check("two do, through Umbriel", until(lambda: goodbyes() == [good]), goodbyes())
process.terminate()
finish()
