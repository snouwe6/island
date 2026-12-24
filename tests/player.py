"""A music player that plays nothing, for `music.py`: it can be told to be as odd as real ones are.

It reads changes as lines of JSON, and prints every function that is called.
"""
import asyncio
import json
import sys
import time

from dbus_fast import PropertyAccess, Variant
from dbus_fast.aio import MessageBus
from dbus_fast.service import ServiceInterface, dbus_property, method, signal

NAME = sys.argv[1]
READ = PropertyAccess.READ


ABOUT = {"identity": NAME, "entry": "", "raise": False, **json.loads(sys.argv[2] if len(sys.argv) > 2 else "{}")}


class Program(ServiceInterface):
    """The program behind the player."""

    def __init__(self):
        super().__init__("org.mpris.MediaPlayer2")

    @method()
    def Raise(self):
        print("Raise", flush=True)

    @dbus_property(access=READ)
    def Identity(self) -> "s":
        return ABOUT["identity"]

    @dbus_property(access=READ)
    def DesktopEntry(self) -> "s":
        return ABOUT["entry"]

    @dbus_property(access=READ)
    def CanRaise(self) -> "b":
        return ABOUT["raise"]


class Player(ServiceInterface):
    def __init__(self):
        super().__init__("org.mpris.MediaPlayer2.Player")
        self.now = {"status": "Stopped", "title": "", "artist": "", "length": 0, "cover": "", "id": 1,
                    "position": 0, "next": True, "previous": True, "seek": True, "obeys": True}
        self.since = time.monotonic()  # when it was at that position

    def position(self):
        """A song that plays goes on."""
        gone = time.monotonic() - self.since if self.now["status"] == "Playing" else 0
        return min(self.now["position"] + gone, self.now["length"] or float("inf"))

    def metadata(self):
        now = self.now
        song = {"mpris:trackid": Variant("o", f"/song/{now['id']}"), "xesam:title": Variant("s", now["title"]),
                "xesam:artist": Variant("as", [now["artist"]] if now["artist"] else [])}
        if now["length"]:
            song["mpris:length"] = Variant("x", int(now["length"] * 1e6))
        if now["cover"]:
            song["mpris:artUrl"] = Variant("s", now["cover"])
        return song

    def change(self, changes):
        seeked, quiet = changes.pop("seeked", None), changes.pop("quiet", False)
        changes.setdefault("position", self.position())
        self.since = time.monotonic()
        self.now.update(changes)
        if not quiet:
            self.emit_properties_changed({"PlaybackStatus": self.now["status"], "Metadata": self.metadata()})
        if seeked is not None:
            self.Seeked(int(seeked * 1e6))

    def told(self, what, **changes):
        print(what, flush=True)
        if self.now["obeys"] and changes:
            self.change(changes)

    @method()
    def PlayPause(self):
        self.told("PlayPause", status="Paused" if self.now["status"] == "Playing" else "Playing")

    @method()
    def Play(self):
        self.told("Play", status="Playing")

    @method()
    def Pause(self):
        self.told("Pause", status="Paused")

    @method()
    def Next(self):
        self.told("Next")

    @method()
    def Previous(self):
        self.told("Previous")

    @method()
    def SetPosition(self, song: "o", to: "x"):
        self.told(f"SetPosition {song} {to / 1e6:.0f}", position=to / 1e6, seeked=to / 1e6)

    @signal()
    def Seeked(self, to) -> "x":
        return to

    @dbus_property(access=READ)
    def PlaybackStatus(self) -> "s":
        return self.now["status"]

    @dbus_property(access=READ)
    def Metadata(self) -> "a{sv}":
        return self.metadata()

    @dbus_property(access=READ)
    def Position(self) -> "x":
        return int(self.position() * 1e6)

    @dbus_property(access=READ)
    def CanGoNext(self) -> "b":
        return self.now["next"]

    @dbus_property(access=READ)
    def CanGoPrevious(self) -> "b":
        return self.now["previous"]

    @dbus_property(access=READ)
    def CanSeek(self) -> "b":
        return self.now["seek"]


async def main():
    bus = await MessageBus().connect()
    player = Player()
    bus.export("/org/mpris/MediaPlayer2", player)
    bus.export("/org/mpris/MediaPlayer2", Program())
    await bus.request_name("org.mpris.MediaPlayer2." + NAME)
    lines = asyncio.StreamReader()
    await asyncio.get_running_loop().connect_read_pipe(lambda: asyncio.StreamReaderProtocol(lines), sys.stdin)
    while line := await lines.readline():
        player.change(json.loads(line))


asyncio.run(main())
