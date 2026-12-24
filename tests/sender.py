"""Programs that send notifications, for tests. Each has its own connection to the bus, as real ones do."""
import asyncio
import threading

from dbus_fast import Message, MessageType, Variant
from dbus_fast.aio import MessageBus
from dbus_fast.constants import NameFlag, ReleaseNameReply, RequestNameReply  # noqa: F401

NAME, PATH = "org.freedesktop.Notifications", "/org/freedesktop/Notifications"
LOOP = asyncio.new_event_loop()
threading.Thread(target=LOOP.run_forever, daemon=True).start()


def wait(coroutine, seconds=5):
    return asyncio.run_coroutine_threadsafe(coroutine, LOOP).result(seconds)


class Sender:
    def __init__(self, name="Tester"):
        self.name, self.heard = name, []
        self.bus = wait(self.connect())

    async def connect(self):
        bus = await MessageBus().connect()
        bus.add_message_handler(self.hear)
        # As libnotify does: everything the server says, also to others if it says it aloud.
        await bus.call(Message(destination="org.freedesktop.DBus", path="/org/freedesktop/DBus",
                               interface="org.freedesktop.DBus", member="AddMatch", signature="s",
                               body=[f"type='signal',interface='{NAME}'"]))
        return bus

    def hear(self, message):
        if message.message_type == MessageType.SIGNAL and message.interface == NAME:
            self.heard.append((message.member, *message.body))

    def ask(self, member, signature="", *body):
        """The answer, or the name of the error."""
        answer = wait(self.bus.call(Message(destination=NAME, path=PATH, interface=NAME, member=member,
                                            signature=signature, body=list(body))))
        return answer.error_name if answer.message_type == MessageType.ERROR else answer.body

    def send(self, title="Title", body="", replaces=0, icon="", actions=(), expire=-1, **hints):
        hints = {k.replace("_", "-"): v for k, v in hints.items()}
        return self.ask("Notify", "susssasa{sv}i", self.name, replaces, icon, title, body, list(actions), hints,
                        expire)[0]

    def own(self):
        """Be the notification server. True if it is now."""
        return wait(self.bus.request_name(NAME, NameFlag.NONE)) == RequestNameReply.PRIMARY_OWNER

    def disown(self):
        wait(self.bus.release_name(NAME))

    def leave(self):
        LOOP.call_soon_threadsafe(self.bus.disconnect)


def picture(width, height, channels=4, stride=None, data=None):
    stride = width * channels if stride is None else stride
    data = bytes([200, 40, 40, 255][:channels]) * (width * height) if data is None else data
    return Variant("(iiibiiay)", [width, height, stride, channels == 4, 8, channels, data])


def urgency(n):
    return Variant("y", n)
