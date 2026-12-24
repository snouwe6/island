"""A stand-in for BlueZ: an adapter and four devices, for bluetooth.py.

It speaks on the bus that DBUS_SYSTEM_BUS_ADDRESS names and writes down what it is told. Pairing the
speaker asks the one who pairs whether the number is right, as real devices do.
"""
import asyncio
import sys

from dbus_fast import BusType, DBusError, Message, Variant
from dbus_fast.aio import MessageBus
from dbus_fast.constants import PropertyAccess
from dbus_fast.service import ServiceInterface, dbus_property, method

HCI = "/org/bluez/hci0"


def tell(*words):
    print(*words, flush=True)


def at_a_bad_moment(bus, question):
    """Ask while the island waits for the list of devices: just before that answer. It once missed those."""
    answered = asyncio.get_running_loop().create_future()

    def before_the_list(message):
        if message.member == "GetManagedObjects":
            bus.remove_message_handler(before_the_list)
            bus._call(question, lambda reply, problem: answered.set_result(reply))

    bus.add_message_handler(before_the_list)
    return answered


def agents_question(member, signature, body):
    return Message(destination=Agents.owner, path="/island/agent", member=member, interface="org.bluez.Agent1",
                   signature=signature, body=body)


def said_yes(reply):
    # Hanging up is no answer.
    if reply.error_name not in (None, "org.bluez.Error.Rejected"):
        tell("odd answer", reply.error_name)
    return reply.error_name is None


class Agents(ServiceInterface):
    agent = None
    # Whose it is. BlueZ asks nobody else.
    owner = None

    def __init__(self):
        super().__init__("org.bluez.AgentManager1")

    @method()
    def RegisterAgent(self, path: "o", capability: "s"):
        if Agents.agent:
            raise DBusError("org.bluez.Error.AlreadyExists", "Already Exists")
        Agents.agent = path
        tell("agent", capability)

    @method()
    def UnregisterAgent(self, path: "o"):
        Agents.agent = None
        tell("no agent")


class Adapter(ServiceInterface):
    def __init__(self):
        super().__init__("org.bluez.Adapter1")
        self.powered = True

    @dbus_property()
    def Powered(self) -> "b":
        return self.powered

    @Powered.setter
    def Powered(self, on: "b"):
        self.powered = on
        tell("power", on)
        self.emit_properties_changed({"Powered": on})

    @method()
    def StartDiscovery(self):
        tell("search")

    @method()
    def StopDiscovery(self):
        tell("no search")


class Device(ServiceInterface):
    def __init__(self, bus, number, name, paired=False, trouble=""):
        super().__init__("org.bluez.Device1")
        self.bus, self.called, self.paired, self.trouble = bus, name, paired, trouble
        self.address = f"00:00:00:00:00:0{number}"
        self.path = f"{HCI}/dev_{self.address.replace(':', '_')}"
        self.trusted = self.connected = False

    @dbus_property(access=PropertyAccess.READ)
    def Adapter(self) -> "o":
        return HCI

    @dbus_property(access=PropertyAccess.READ)
    def Address(self) -> "s":
        return self.address

    @dbus_property(access=PropertyAccess.READ)
    def Alias(self) -> "s":
        return self.called or self.address.replace(":", "-")

    @dbus_property(access=PropertyAccess.READ)
    def Name(self) -> "s":
        return self.called

    @dbus_property(access=PropertyAccess.READ)
    def Paired(self) -> "b":
        return self.paired

    @dbus_property(access=PropertyAccess.READ)
    def Connected(self) -> "b":
        return self.connected

    @dbus_property()
    def Trusted(self) -> "b":
        return self.trusted

    @Trusted.setter
    def Trusted(self, yes: "b"):
        self.trusted = yes
        tell("trust", self.called)

    @method()
    async def Pair(self):
        tell("pair", self.called)
        answer = said_yes(await Device.asked)
        tell("answer", "yes" if answer else "no")
        if not answer:
            raise DBusError("org.bluez.Error.AuthenticationRejected", "Authentication Rejected")
        self.paired = True
        self.emit_properties_changed({"Paired": True})

    @method()
    async def Connect(self):
        tell("connect", self.called)
        await asyncio.sleep(0.6)
        if self.trouble:
            raise DBusError("org.bluez.Error.Failed", self.trouble)
        self.connected = True
        self.emit_properties_changed({"Connected": True})

    @method()
    async def Disconnect(self):
        tell("disconnect", self.called)
        self.connected = False
        self.emit_properties_changed({"Connected": False})

    @method()
    def CancelPairing(self):
        tell("cancel")


class Battery(ServiceInterface):
    def __init__(self):
        super().__init__("org.bluez.Battery1")

    @dbus_property(access=PropertyAccess.READ)
    def Percentage(self) -> "y":
        return 85


async def main():
    bus = await MessageBus(bus_type=BusType.SYSTEM).connect()
    bus.export("/org/bluez", Agents())

    def notice(message):
        if message.member == "RegisterAgent":
            Agents.owner = message.sender
        if message.member == "Pair":  # now, because the island asks for the list right after it
            Device.asked = at_a_bad_moment(bus, agents_question("RequestConfirmation", "ou", [message.path, 4711]))

    bus.add_message_handler(notice)
    bus.export(HCI, Adapter())
    devices = [Device(bus, 1, "Headset", paired=True), Device(bus, 2, "Old Mouse", paired=True, trouble="br-connection-page-timeout"),
               Device(bus, 3, "Speaker"), Device(bus, 4, "")]
    for device in devices:
        bus.export(device.path, device)
    bus.export(devices[0].path, Battery())
    await bus.request_name("org.bluez")
    tell("ready")
    # A stranger on the bus must not get a yes from the island's agent.
    loop = asyncio.get_running_loop()
    lines = asyncio.StreamReader()
    await loop.connect_read_pipe(lambda: asyncio.StreamReaderProtocol(lines), sys.stdin)
    while line := (await lines.readline()).decode().strip():
        if line == "stranger":
            said = await bus.call(agents_question("RequestConfirmation", "ou", [devices[1].path, 1]))
            tell("stranger", "yes" if said_yes(said) else "no")


asyncio.run(main())
