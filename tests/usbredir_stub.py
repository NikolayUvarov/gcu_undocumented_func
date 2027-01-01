"""USB devices made in Python for QEMU's `usb-redir`, where QEMU has none of its own: `CaptureStick`, the sound of an MS2109
HDMI capture stick, which only records (205-DRV-0170), `MotionCamera`, a camera of Motion JPEG (158-DRV-0203), and
`HalfKeyboard`, a keyboard whose mouse interface cannot be set up (211-DRV-0008). A device speaks the usbredir protocol (facts from its published description, spice/usbredir
docs/usb-redirection-protocol.md) on a Unix socket QEMU connects to:

    stick = CaptureStick(path); stick.start()
    qemu … -chardev socket,id=stick,path=PATH -device usb-redir,chardev=stick,bus=…

The capture stick describes one channel at 96000 Hz, as the real one, and sends two at 48000: two bytes that belong to no frame, then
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
    SET_ALT, GET_ALT, ALT_STATUS, START_ISO, STOP_ISO, ISO_STATUS, START_INTERRUPT, STOP_INTERRUPT, INTERRUPT_STATUS = range(18)
CANCEL, CONTROL, ISO, INTERRUPT = 21, 100, 102, 103
SUCCESS, CANCELLED, IO_ERROR, STALL = 0, 1, 3, 4
LOW, HIGH = 0, 2  # speeds, as CONNECT names them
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


class Device(threading.Thread):
    """What every device here has: the greeting, the connection, and the requests of QEMU handed to `control` and `handle`.
    A subclass gives `HELLO_NAME`, `CONNECTED` (CONNECT's body), `describe`, `control` and `handle`."""
    def __init__(self, path):
        super().__init__(daemon=True)
        self.listener = socket.socket(socket.AF_UNIX)
        self.listener.bind(str(path))
        self.listener.listen(1)
        self.lock = threading.Lock()  # the socket is written by this thread and by the test's
        self.peer, self.error = None, None

    def send(self, kind, body=b"", ident=0):
        with self.lock:
            self.peer.sendall(struct.pack("<IIQ", kind, len(body), ident) + body)

    def unplug(self):
        self.send(DISCONNECT)

    def close(self):
        for s in (self.peer, self.listener):
            if s:
                s.close()

    # A control transfer's answer: its bytes, or None for a stall.
    def reply(self, body, answer, ident):
        endpoint, request, kind, _, value, index, length = struct.unpack("<BBBBHHH", body[:10])
        answer = None if answer is None else answer[:length]
        status = STALL if answer is None else SUCCESS
        self.send(CONTROL, struct.pack("<BBBBHHH", endpoint, request, kind, status, value, index, len(answer or b"")) + (answer or b""), ident)

    # What the device does by itself, between QEMU's requests.
    def stream(self):
        pass

    def run(self):
        try:
            self.peer = self.listener.accept()[0]
            # The greeting's own identifier is 32 bits wide, the later ones 64 (both sides announce that).
            self.peer.sendall(struct.pack("<III", HELLO, 68, 0) + self.HELLO_NAME.ljust(64, b"\0") + struct.pack("<I", CAPS))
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
                        self.send(CONNECT, self.CONNECTED)
                self.stream()
        except OSError as error:  # QEMU ended, or `close`
            self.error = error


class CaptureStick(Device):
    HELLO_NAME = b"MIND's capture stick"
    CONNECTED = struct.pack("<BBBBHHH", HIGH, 0xEF, 2, 1, VENDOR, PRODUCT, 0x2100)

    def __init__(self, path):
        super().__init__(path)
        self.alt, self.streaming, self.streams, self.packets = 0, False, 0, 0
        # After so many more packets, of whichever stream, the next one that ends inside a frame comes in error, its bytes gone; then None again.
        self.lose = None

    def unplug(self):
        self.streaming = False
        super().unplug()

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
        _, request, kind, _, value, _, _ = struct.unpack("<BBBBHHH", body[:10])
        self.reply(body, {1: DEVICE, 2: CONFIGURATION}.get(value >> 8) if (kind, request) == (0x80, 6) else None, ident)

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
            if self.lose:
                self.lose -= 1
            if self.lose == 0 and size % 4:
                self.lose = None
                self.send(ISO, struct.pack("<BBH", ENDPOINT, IO_ERROR, 0), self.sent)
            else:
                self.send(ISO, struct.pack("<BBH", ENDPOINT, SUCCESS, size) + self.sound[:size], self.sent)
            del self.sound[:size]
            self.sent += 1
            self.packets += 1


CAMERA_ENDPOINT, CAMERA_PACKETS, CAMERA_STREAMING = 0x81, (0, 128, 1024), 1  # the packets of its settings


def plain_jpeg(width, height, colour, blocks=None):
    """A baseline JPEG of one colour (Y, Cb, Cr). With `blocks` its picture is cut off after so many groups of three blocks."""
    segment = lambda marker, body: bytes([0xFF, marker]) + struct.pack(">H", len(body) + 2) + body
    # Every step of the quantization 1; a DC code of 4 bits for each size 0 to 11, an AC code of 1 bit for the block's end.
    tables = (segment(0xDB, bytes([0]) + bytes([1]) * 64) + segment(0xC4, bytes([0x00, 0, 0, 0, 12] + [0] * 12 + list(range(12))))
              + segment(0xC4, bytes([0x10, 1] + [0] * 15 + [0])))
    frame = segment(0xC0, struct.pack(">BHHB", 8, height, width, 3) + b"".join(bytes([n, 0x11, 0]) for n in (1, 2, 3)))
    scan = segment(0xDA, bytes([3, 1, 0, 2, 0, 3, 0, 0, 63, 0]))
    bits = ""
    for value in colour:
        level = 8 * (value - 128)
        size = abs(level).bit_length()
        bits += f"{size:04b}" + (f"{level if level > 0 else level + (1 << size) - 1:0{size}b}" if size else "") + "0"
    groups = ((width + 7) // 8) * ((height + 7) // 8)
    bits += "00000" * 3 * ((groups if blocks is None else blocks) - 1)
    bits += "1" * (-len(bits) % 8)
    data = int(bits, 2).to_bytes(len(bits) // 8, "big").replace(b"\xFF", b"\xFF\0")
    return b"\xFF\xD8" + tables + frame + scan + data + b"\xFF\xD9"


def camera_configuration(width, height, rate):
    """A camera of UVC 1.0 with one format, Motion JPEG, of one size and rate, and two isochronous settings: 128 and 1024 bytes a millisecond."""
    interface = lambda number, setting, endpoints, subclass: bytes([9, 4, number, setting, endpoints, 0x0E, subclass, 0, 0])
    interval = 10_000_000 // rate
    frame = struct.pack("<BBBBBHHIIIIBI", 30, 0x24, 7, 1, 0, width, height, 1_000_000, 8_000_000, width * height * 2, interval, 1, interval)
    formats = bytes([11, 0x24, 6, 1, 1, 1, 1, 0, 0, 0, 0]) + frame
    header = bytes([14, 0x24, 1, 1]) + struct.pack("<H", 14 + len(formats)) + bytes([CAMERA_ENDPOINT, 0, 2, 0, 0, 0, 1, 0])
    body = (bytes([8, 0x0B, 0, 2, 0x0E, 3, 0, 0]) + interface(0, 0, 0, 1) + bytes([13, 0x24, 1, 0, 1, 13, 0, 0x80, 0x8D, 0x5B, 0, 1, CAMERA_STREAMING])
            + interface(CAMERA_STREAMING, 0, 0, 2) + header + formats
            + b"".join(interface(CAMERA_STREAMING, n, 1, 2) + bytes([7, 5, CAMERA_ENDPOINT, 5]) + struct.pack("<HB", size, 4) for n, size in enumerate(CAMERA_PACKETS) if n))
    return struct.pack("<BBHBBBBB", 9, 2, 9 + len(body), 2, 1, 0, 0x80, 250) + body


class MotionCamera(Device):
    """A camera of the USB video class that sends `frames`, JPEG files, in turn at `rate` a second (158-DRV-0203). `odd`: as two
    cameras of the A733's board do, it commits to payloads of 0 bytes and sends a frame of 4 bytes after each picture (158-DRV-0204)."""
    HELLO_NAME = b"MIND's Motion JPEG camera"
    CONNECTED = struct.pack("<BBBBHHH", HIGH, 0xEF, 2, 1, 0x1209, 0x0001, 0x0100)
    DEVICE = bytes([18, 1, 0, 2, 0xEF, 2, 1, 64]) + struct.pack("<HHH", 0x1209, 0x0001, 0x0100) + bytes([0, 2, 0, 1])

    def __init__(self, path, name, frames, width, height, rate, odd=False):
        super().__init__(path)
        self.frames, self.rate, self.odd, self.configuration = frames, rate, odd, camera_configuration(width, height, rate)
        self.strings = {0: bytes([4, 3, 9, 4]), 2: bytes([2 + 2 * len(name), 3]) + name.encode("utf-16-le")}
        # What the probe and the commit answer: the one format, the largest frame and a packet's bytes.
        self.probe = struct.pack("<HBBIHHHHHII", 1, 1, 1, 10_000_000 // rate, 0, 0, 0, 0, 0, max(map(len, frames)), 0 if odd else CAMERA_PACKETS[-1])
        self.alt, self.streaming, self.sent, self.pictures = 0, False, 0, 0

    def describe(self):
        kind, interval, interface, size = [255] * 32, [0] * 32, [0] * 32, [0] * 32
        kind[0] = kind[16] = 0
        size[0] = size[16] = 64
        if self.alt:
            at = 16 + (CAMERA_ENDPOINT & 15)
            kind[at], interval[at], interface[at], size[at] = 1, 8, CAMERA_STREAMING, CAMERA_PACKETS[self.alt]
        self.send(EP_INFO, struct.pack("<32B32B32B32H", *kind, *interval, *interface, *size))
        self.send(INTERFACE_INFO, struct.pack("<I32B32B32B32B", 2, *([0, CAMERA_STREAMING] + [0] * 30), *([14, 14] + [0] * 30), *([1, 2] + [0] * 30), *[0] * 32))

    def control(self, body, ident):
        endpoint, request, kind, _, value, index, length = struct.unpack("<BBBBHHH", body[:10])
        if kind == 0x21:  # a probe or a commit set: taken whole, as a camera that gives one thing takes it
            self.send(CONTROL, struct.pack("<BBBBHHH", endpoint, request, kind, SUCCESS, value, index, length), ident)
        elif kind == 0xA1:
            self.reply(body, self.probe if value >> 8 in (1, 2) and index == CAMERA_STREAMING else None, ident)
        else:
            what = {1: self.DEVICE, 2: self.configuration, 3: self.strings.get(value & 255)}
            self.reply(body, what.get(value >> 8) if (kind, request) == (0x80, 6) else None, ident)

    def handle(self, kind, body, ident):
        if kind == CONTROL:
            self.control(body, ident)
        elif kind in (SET_CONFIGURATION, GET_CONFIGURATION):
            self.send(CONFIGURATION_STATUS, bytes([SUCCESS, 1]), ident)
        elif kind in (SET_ALT, GET_ALT):
            if kind == SET_ALT and body[0] == CAMERA_STREAMING:
                self.alt, self.streaming = body[1], False
                self.describe()
            self.send(ALT_STATUS, bytes([SUCCESS, body[0], self.alt if body[0] == CAMERA_STREAMING else 0]), ident)
        elif kind == START_ISO:
            self.streaming, self.began, self.sent, self.due, self.left, self.id, self.empty = True, time.monotonic(), 0, 0, b"", 0, False
            self.send(ISO_STATUS, bytes([SUCCESS, body[0]]), ident)
        elif kind == STOP_ISO:
            self.streaming = False
            self.send(ISO_STATUS, bytes([SUCCESS, body[0]]), ident)
        elif kind == RESET:
            self.alt, self.streaming = 0, False

    # The packets due by now, one a millisecond: a header of two bytes and a piece of the picture, or the header alone.
    def stream(self):
        room = CAMERA_PACKETS[self.alt] - 2
        while self.streaming and self.sent < (time.monotonic() - self.began) * 1000:
            if not self.left and self.empty:
                self.left, self.id, self.empty = b"\xFF\xD8\xFF\xD9", self.id ^ 1, False
            elif not self.left and self.sent >= self.due:
                self.left, self.id, self.empty = self.frames[self.pictures % len(self.frames)], self.id ^ 1, self.odd
                self.pictures, self.due = self.pictures + 1, self.due + 1000 / self.rate
            piece, self.left = self.left[:room], self.left[room:]
            packet = bytes([2, 0x80 | self.id | (2 if piece and not self.left else 0)]) + piece
            self.send(ISO, struct.pack("<BBH", CAMERA_ENDPOINT, SUCCESS, len(packet)) + packet, self.sent)
            self.sent += 1


KEYS_ENDPOINT, MOUSE_ENDPOINT = 0x81, 0x82
KEYBOARD_REPORT = bytes([5, 1, 9, 6, 0xA1, 1, 5, 7, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0, 0x25, 1, 0x75, 1, 0x95, 8, 0x81, 2,
                         0x95, 1, 0x75, 8, 0x81, 1, 0x95, 6, 0x75, 8, 0x15, 0, 0x25, 0x65, 5, 7, 0x19, 0, 0x29, 0x65, 0x81, 0, 0xC0])


class HalfKeyboard(Device):
    """A keyboard and mouse in one device, low speed as the receiver 1A81:1006 that failed on the MacBook Pro, or high speed
    for an EHCI. The keyboard works. Every class request and descriptor of the mouse's interface is refused with a stall,
    or, with `silent`, never answered. `asked`: how many such requests came."""
    VENDOR, PRODUCT = 0x1A81, 0x1006
    HELLO_NAME = b"MIND's half keyboard"
    BODY = bytes([
        9, 4, 0, 0, 1, 3, 1, 1, 0,
        9, 0x21, 0x10, 1, 0, 1, 0x22, len(KEYBOARD_REPORT), 0,
        7, 5, KEYS_ENDPOINT, 3, 8, 0, 10,
        9, 4, 1, 0, 1, 3, 1, 2, 0,
        9, 0x21, 0x10, 1, 0, 1, 0x22, 52, 0,
        7, 5, MOUSE_ENDPOINT, 3, 4, 0, 10,
    ])
    CONFIGURATION = struct.pack("<BBHBBBBB", 9, 2, 9 + len(BODY), 2, 1, 0, 0xA0, 50) + BODY

    def __init__(self, path, silent=False, speed=LOW):
        super().__init__(path)
        self.packet, version = (8, 0x0110) if speed == LOW else (64, 0x0200)
        self.CONNECTED = struct.pack("<BBBBHHH", speed, 0, 0, 0, self.VENDOR, self.PRODUCT, version)
        self.DEVICE = struct.pack("<BBHBBBBHHHBBBB", 18, 1, version, 0, 0, 0, self.packet, self.VENDOR, self.PRODUCT, version, 0, 0, 0, 1)
        self.silent, self.asked, self.reports, self.listening = silent, 0, [], False

    def describe(self):
        kind, interval, interface, size = [255] * 32, [0] * 32, [0] * 32, [0] * 32
        kind[0] = kind[16] = 0
        size[0] = size[16] = self.packet
        kind[17], interval[17], interface[17], size[17] = 3, 10, 0, 8
        kind[18], interval[18], interface[18], size[18] = 3, 10, 1, 4
        self.send(EP_INFO, struct.pack("<32B32B32B32H", *kind, *interval, *interface, *size))
        self.send(INTERFACE_INFO, struct.pack("<I32B32B32B32B", 2, *([0, 1] + [0] * 30), *([3, 3] + [0] * 30), *([1, 1] + [0] * 30), *([1, 2] + [0] * 30)))

    def control(self, body, ident):
        _, request, kind, _, value, index, _ = struct.unpack("<BBBBHHH", body[:10])
        if kind & 0x1F == 1 and index & 0xFF == 1:
            self.asked += 1
            if not self.silent:
                self.reply(body, None, ident)
        elif (kind, request) == (0x80, 6):
            self.reply(body, {1: self.DEVICE, 2: self.CONFIGURATION}.get(value >> 8), ident)
        elif (kind, request, value >> 8) == (0x81, 6, 0x22):
            self.reply(body, KEYBOARD_REPORT, ident)
        else:
            self.reply(body, b"" if kind == 0x21 else None, ident)  # SET_IDLE, SET_PROTOCOL and the lights of the keyboard

    def handle(self, kind, body, ident):
        if kind == CONTROL:
            self.control(body, ident)
        elif kind == CANCEL:  # a request the host gave up on
            self.send(CONTROL, struct.pack("<BBBBHHH", 0, 0, 0, CANCELLED, 0, 0, 0), ident)
        elif kind in (SET_CONFIGURATION, GET_CONFIGURATION):
            self.send(CONFIGURATION_STATUS, bytes([SUCCESS, 1]), ident)
        elif kind in (SET_ALT, GET_ALT):
            self.send(ALT_STATUS, bytes([SUCCESS, body[0], 0]), ident)
        elif kind in (START_INTERRUPT, STOP_INTERRUPT):
            if body[0] == KEYS_ENDPOINT:
                self.listening = kind == START_INTERRUPT
            self.send(INTERRUPT_STATUS, bytes([SUCCESS, body[0]]), ident)

    def press(self, *usages):
        """Each key down and up again, by its HID usage."""
        for usage in usages:
            self.reports += [bytes([0, 0, usage, 0, 0, 0, 0, 0]), bytes(8)]

    # A report every 20 ms while the host listens.
    def stream(self):
        if self.reports and self.listening:
            self.send(INTERRUPT, struct.pack("<BBH", KEYS_ENDPOINT, SUCCESS, 8) + self.reports.pop(0))
            time.sleep(.02)


class SilentKeyboard(HalfKeyboard):
    """The same device, which answers no request at all, not even for its device descriptor. `asked`: how many came."""
    def control(self, body, ident):
        self.asked += 1
