"""A stand-in for logind, for session.py. It only writes down what it is told: nothing sleeps or ends.

It speaks on the bus that DBUS_SYSTEM_BUS_ADDRESS names, and on no other. Lines it takes:
    locks yes|no        whether somebody answers when the screen is to be locked
    locked yes|no       the screen is locked, or open again
    can METHOD ANSWER   what CanMETHOD says
    block WHAT|WHO|WHY  a program is in the way; an empty line takes it away
"""
import asyncio
import os
import sys

from dbus_fast.aio import MessageBus
from dbus_fast.constants import PropertyAccess
from dbus_fast.service import ServiceInterface, dbus_property, method

ADDRESS = os.environ["DBUS_SYSTEM_BUS_ADDRESS"]
assert os.path.dirname(ADDRESS.removeprefix("unix:path=")) == os.environ["XDG_RUNTIME_DIR"], "not the test's own bus"
SESSION = "/org/freedesktop/login1/session/auto"


def tell(*words):
    print(*words, flush=True)


class Session(ServiceInterface):
    def __init__(self):
        super().__init__("org.freedesktop.login1.Session")
        self.locks, self.locked = True, False

    @method()
    async def Lock(self):
        tell("lock")
        if self.locks:
            await asyncio.sleep(0.2)  # a real one takes a moment
            self.locked = True

    @dbus_property(access=PropertyAccess.READ)
    def LockedHint(self) -> "b":
        return self.locked


class Manager(ServiceInterface):
    def __init__(self):
        super().__init__("org.freedesktop.login1.Manager")
        self.can = {"PowerOff": "yes", "Reboot": "yes", "Suspend": "yes", "Hibernate": "na"}
        self.blocks = [["handle-power-key", "Old Shell", "its keys", "block", 1000, 7],
                       ["sleep", "Radio", "wants to know", "delay", 1000, 8]]

    @method()
    def GetSession(self, number: "s") -> "o":
        return SESSION

    @method()
    def ListInhibitors(self) -> "a(ssssuu)":
        return self.blocks

    @method()
    def CanPowerOff(self) -> "s":
        return self.can["PowerOff"]

    @method()
    def CanReboot(self) -> "s":
        return self.can["Reboot"]

    @method()
    def CanSuspend(self) -> "s":
        return self.can["Suspend"]

    @method()
    def CanHibernate(self) -> "s":
        return self.can["Hibernate"]

    @method()
    def PowerOff(self, interactive: "b"):
        tell("power off")

    @method()
    def Reboot(self, interactive: "b"):
        tell("reboot")

    @method()
    def Suspend(self, interactive: "b"):
        tell("suspend")

    @method()
    def Hibernate(self, interactive: "b"):
        tell("hibernate")


async def main():
    bus = await MessageBus(bus_address=ADDRESS).connect()
    manager, session = Manager(), Session()
    bus.export("/org/freedesktop/login1", manager)
    bus.export(SESSION, session)
    await bus.request_name("org.freedesktop.login1")
    tell("ready")
    lines = asyncio.StreamReader()
    await asyncio.get_running_loop().connect_read_pipe(lambda: asyncio.StreamReaderProtocol(lines), sys.stdin)
    while line := (await lines.readline()).decode():
        word, _, rest = line.strip().partition(" ")
        if word == "locks":
            session.locks = rest == "yes"
        elif word == "locked":
            session.locked = rest == "yes"
        elif word == "can":
            name, answer = rest.split()
            manager.can[name] = answer
        elif word == "block":
            manager.blocks = [[*rest.split("|"), "block", 1000, 9]] if rest else []


asyncio.run(main())
