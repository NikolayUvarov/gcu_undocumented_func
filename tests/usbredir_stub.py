"""A USB device made in Python for QEMU's `usb-redir` (205-DRV-0170): the sound of an MS2109 HDMI capture stick, which
only records. QEMU has no such device of its own. The device speaks the usbredir protocol (facts from its published
description, spice/usbredir docs/usb-redirection-protocol.md) on a Unix socket QEMU connects to:

    stick = CaptureStick(path); stick.start()
    qemu … -chardev socket,id=stick,path=PATH -device usb-redir,chardev=stick,bus=…

It describes one channel at 96000 Hz, as the real one, and sends two at 48000: two bytes that belong to no frame, then
frames of (LEFT, RIGHT), a packet a millisecond, cut within frames. So a reader that takes the bytes as they stand finds
the channels swapped, and one that drops a packet's odd end finds neither value."""
import socket
import struct
import threading
import time

LEFT, RIGHT = 1000, -2000
LEAD = struct.pack("<h", 30000)  # the two bytes before the first frame: heard only by a reader that does not skip them
SIZES = (190, 194, 192)  # packets' lengths, 192 bytes on average

HELLO, CONNECT, DISCONNECT, RESET, INTERFACE_INFO, EP_INFO, SET_CONFIGURATION, GET_CONFIGURATION, CONFIGURATION_STATUS, \
    SET_ALT, GET_ALT, ALT_STATUS, START_ISO, STOP_ISO, ISO_STATUS = range(15)
CONTROL, ISO = 100, 102
SUCCESS, IO_ERROR, STALL = 0, 3, 4
CAPS = 1 << 1 | 1 << 4 | 1 << 5 | 1 << 6  # the device's version, packet sizes, identifiers of 64 bits, bulk lengths of 32: QEMU's xHCI asks for all

VENDOR, PRODUCT, ENDPOINT, PACKET = 0x534D, 0x2109, 0x82, 256
CONTROL_INTERFACE, STREAMING = 2, 3
DEVICE = bytes([18, 1, 0, 2, 0xEF, 2, 1, 64]) + struct.pack("<HHH", VENDOR, PRODUCT, 0x2100) + bytes([0, 0, 0, 1])
# The real stick's audio interfaces, byte for byte (tests/uac_host.rs has the same).
BODY = bytes([
    8, 0x0B, 2, 2, 1, 1, 0, 0,
    9, 4, 2, 0, 0, 1, 1, 0, 0,
    9, 0x24, 1, 0, 1, 0x26, 0, 1, 3,
    12, 0x24, 2, 1, 2, 6, 0, 2, 3, 0, 0, 0,
    8, 0x24, 6, 2, 1, 1, 1, 0,
    9, 0x24, 3, 3, 1, 1, 0, 2, 0,
    9, 4, 3, 0, 0, 1, 2, 0, 0,
    9, 4, 3, 1, 1, 1, 2, 0, 0,
    7, 0x24, 1, 3, 0, 1, 0,
    11, 0x24, 2, 1, 1, 2, 16, 1, 0x00, 0x77, 0x01,
    9, 5, ENDPOINT, 5, 0, 1, 4, 0, 0,
    7, 0x25, 1, 0, 0, 0, 0,
])
CONFIGURATION = struct.pack("<BBHBBBBB", 9, 2, 9 + len(BODY), 2, 1, 0, 0x80, 250) + BODY


class CaptureStick(threading.Thread):
    def __init__(self, path):
        super().__init__(daemon=True)
        self.listener = socket.socket(socket.AF_UNIX)
        self.listener.bind(str(path))
        self.listener.listen(1)
        self.lock = threading.Lock()  # the socket is written by this thread and by `unplug`
        self.peer, self.alt, self.streaming, self.streams, self.packets, self.error = None, 0, False, 0, 0, None
        self.lose = None  # the packet of the stream that comes in error, its bytes gone; then None again

    def send(self, kind, body=b"", ident=0):
        with self.lock:
            self.peer.sendall(struct.pack("<IIQ", kind, len(body), ident) + body)

    def unplug(self):
        self.streaming = False
        self.send(DISCONNECT)

    def close(self):
        for s in (self.peer, self.listener):
            if s:
                s.close()

    # The endpoints of the settings selected: 0 and 16 are the control endpoint's halves, 16 + n is IN endpoint n.
    def describe(self):
        kind, interval, interface, size = [255] * 32, [0] * 32, [0] * 32, [0] * 32
        kind[0] = kind[16] = 0
        size[0] = size[16] = 64
        if self.alt:
            at = 16 + (ENDPOINT & 15)
            kind[at], interval[at], interface[at], size[at] = 1, 8, STREAMING, PACKET
        self.send(EP_INFO, struct.pack("<32B32B32B32H", *kind, *interval, *interface, *size))
        numbers, subclass = [CONTROL_INTERFACE, STREAMING] + [0] * 30, [1, 2] + [0] * 30
        self.send(INTERFACE_INFO, struct.pack("<I32B32B32B32B", 2, *numbers, *([1, 1] + [0] * 30), *subclass, *[0] * 32))

    def control(self, body, ident):
        endpoint, request, kind, _, value, index, length = struct.unpack("<BBBBHHH", body[:10])
        answer = {1: DEVICE, 2: CONFIGURATION}.get(value >> 8) if (kind, request) == (0x80, 6) else None
        answer = None if answer is None else answer[:length]
        status = STALL if answer is None else SUCCESS
        self.send(CONTROL, struct.pack("<BBBBHHH", endpoint, request, kind, status, value, index, len(answer or b"")) + (answer or b""), ident)

    def handle(self, kind, body, ident):
        if kind == CONTROL:
            self.control(body, ident)
        elif kind in (SET_CONFIGURATION, GET_CONFIGURATION):
            self.send(CONFIGURATION_STATUS, bytes([SUCCESS, 1]), ident)
        elif kind in (SET_ALT, GET_ALT):
            if kind == SET_ALT and body[0] == STREAMING:
                self.alt, self.streaming = body[1], False
                self.describe()
            self.send(ALT_STATUS, bytes([SUCCESS, body[0], self.alt if body[0] == STREAMING else 0]), ident)
        elif kind == START_ISO:
            self.sound, self.began, self.sent = bytearray(LEAD), time.monotonic(), 0
            self.streaming, self.streams = True, self.streams + 1
            self.send(ISO_STATUS, bytes([SUCCESS, body[0]]), ident)
        elif kind == STOP_ISO:
            self.streaming = False
            self.send(ISO_STATUS, bytes([SUCCESS, body[0]]), ident)
        elif kind == RESET:
            self.alt, self.streaming = 0, False

    # The packets due by now, one a millisecond of the host's clock.
    def stream(self):
        while self.streaming and self.sent < (time.monotonic() - self.began) * 1000:
            size = SIZES[self.sent % len(SIZES)]
            while len(self.sound) < size:
                self.sound += struct.pack("<hh", LEFT, RIGHT) * 48
            if self.sent == self.lose:
                self.lose = None
                self.send(ISO, struct.pack("<BBH", ENDPOINT, IO_ERROR, 0), self.sent)
            else:
                self.send(ISO, struct.pack("<BBH", ENDPOINT, SUCCESS, size) + self.sound[:size], self.sent)
            del self.sound[:size]
            self.sent += 1
            self.packets += 1

    def run(self):
        try:
            self.peer = self.listener.accept()[0]
            # The greeting's own identifier is 32 bits wide, the later ones 64 (both sides announce that).
            self.peer.sendall(struct.pack("<III", HELLO, 68, 0) + b"MIND's capture stick".ljust(64, b"\0") + struct.pack("<I", CAPS))
            received, greeted = b"", False
            self.peer.settimeout(.002)
            while True:
                try:
                    data = self.peer.recv(65536)
                    if not data:
                        return
                    received += data
                except TimeoutError:
                    pass
                while len(received) >= (head := 16 if greeted else 12):
                    kind, length = struct.unpack_from("<II", received)
                    if len(received) < head + length:
                        break
                    ident = struct.unpack_from("<Q" if greeted else "<I", received, 8)[0]
                    body, received = received[head:head + length], received[head + length:]
                    if greeted:
                        self.handle(kind, body, ident)
                    else:
                        greeted = True
                        self.describe()
                        self.send(CONNECT, struct.pack("<BBBBHHH", 2, 0xEF, 2, 1, VENDOR, PRODUCT, 0x2100))
                self.stream()
        except OSError as error:  # QEMU ended, or `close`
            self.error = error
