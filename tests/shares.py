"""A stand-in for PipeWire, as far as the island listens to it: who takes pictures of the screen or a camera.
It speaks the native protocol, https://docs.pipewire.org/page_native_protocol.html"""
import os
import socket
import struct
import threading

NODE, LINK, DEVICE = ("PipeWire:Interface:" + kind for kind in ("Node", "Link", "Device"))
SUSPENDED, IDLE, RUNNING = 1, 2, 3


def pod(kind, body):
    whole = struct.pack("<II", len(body), kind) + body
    return whole + b"\0" * (-len(whole) % 8)


def number(n): return pod(4, struct.pack("<i", n))
def long(n): return pod(5, struct.pack("<q", n))
def name(n): return pod(3, struct.pack("<I", n))
def text(t): return pod(8, t.encode() + b"\0")
def group(*parts): return pod(14, b"".join(parts))
def facts(about): return group(number(len(about)), *(text(str(t)) for pair in about.items() for t in pair))


def read(data, at=0):
    size, kind = struct.unpack_from("<II", data, at)
    body, after = data[at + 8:at + 8 + size], at + 8 + (size + 7) // 8 * 8
    if kind == 14:
        parts, at = [], 0
        while at + 8 <= len(body):
            part, at = read(body, at)
            parts.append(part)
        return parts, after
    return struct.unpack("<i", body)[0] if kind == 4 else body[:-1].decode() if kind == 8 else None, after


class Shares:
    def __init__(self):
        self.path = os.environ["XDG_RUNTIME_DIR"] + "/pipewire-0"
        self.things, self.states, self.bound, self.said, self.line = {}, {}, {}, [], None
        self.door = socket.socket(socket.AF_UNIX)
        self.door.bind(self.path)
        self.door.listen()
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            try:
                line, _ = self.door.accept()
            except OSError:
                return
            self.bound, self.line, data = {}, line, b""
            while more := line.recv(65536):
                data += more
                while len(data) >= 16:
                    to, word, _, _ = struct.unpack_from("<IIII", data)
                    size = word & 0xffffff
                    if len(data) < 16 + size:
                        break
                    self.hear(to, word >> 24, read(data[16:16 + size])[0])
                    data = data[16 + size:]
            self.line = None

    def hear(self, to, code, said):
        self.said.append((to, code, said))
        if (to, code) == (0, 5):
            for number_ in self.things:
                self.announce(number_)
            self.send(0, 2, group(number(0), number(77)))  # are you there?
        elif (to, code) == (2, 1):
            self.bound[said[0]] = said[3]
            self.tell_state(said[0])

    def send(self, to, code, body, tail=b""):
        if self.line:
            self.line.sendall(struct.pack("<IIII", to, code << 24 | len(body + tail), 0, 0) + body + tail)

    def announce(self, n):
        kind, about = self.things[n]
        short = {k: v for k, v in about.items() if k != "application.process.id"}  # only the node itself tells
        # What comes after the first part is a footer, and none of our business.
        self.send(2, 0, group(number(n), number(456), text(kind), number(3), facts(short)), group(name(0), long(1)))

    def tell_state(self, n):
        self.send(self.bound[n], 0, group(number(n), number(0), number(0), long(4 | 8), number(1), number(0),
                                          name(self.states[n]), pod(1, b""), facts(self.things[n][1]), group(number(0))))

    def add(self, n, kind, **about):
        self.things[n] = kind, {k.replace("_", "."): v for k, v in about.items()}
        self.states[n] = SUSPENDED
        self.announce(n)

    def remove(self, n):
        del self.things[n]
        self.send(2, 1, group(number(n)))

    def set(self, n, state):
        self.states[n] = state
        if n in self.bound:
            self.tell_state(n)

    def stop(self):
        self.door.close()
        os.unlink(self.path)
        if self.line:
            self.line.shutdown(socket.SHUT_RDWR)
