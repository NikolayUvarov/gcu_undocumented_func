#!/usr/bin/env python3
"""A stand-in Telnet server for the telnet suite (265-APP-0168), Python's standard library only.

`switch` negotiates as a managed switch does: WILL ECHO, WILL SGA, DO TERMINAL-TYPE and DO NAWS, BINARY and every other
option refused once; it also asks for LINEMODE and offers STATUS, as some servers do. It asks for a login (admin, secret-pw; the password not echoed), then draws a full-screen menu with
CSI sequences, SGR, DEC line drawing and a window title, drawn again at each NAWS: 1 shows the ports, 2 the version, q
says Bye. on the last row and closes. IAC AYT is answered [Yes]. `line` is a line protocol with no Telnet at all, as
`telnet --raw` meets one: 220 at the start, 250 and the line for each line, 221 and the close for QUIT.

Each server keeps what it saw in `server.events`, which the suite waits on: the states, the terminal type, each window
size, the options and commands, the lines. Run alone: python3 tests/telnetsim.py [--line] [--port N].
"""
import argparse
import codecs
import socket
import socketserver
import threading
import time

IAC, DONT, DO, WONT, WILL, SB, SE = 255, 254, 253, 252, 251, 250, 240
COMMANDS = {243: "BRK", 244: "IP", 245: "AO", 246: "AYT", 247: "EC", 248: "EL", 249: "GA", 241: "NOP"}
VERBS = {DO: "DO", DONT: "DONT", WILL: "WILL", WONT: "WONT"}
BINARY, ECHO, SGA, STATUS, TTYPE, NAWS, LINEMODE = 0, 1, 3, 5, 24, 31, 34
OURS, HIS = {ECHO, SGA}, {SGA, TTYPE, NAWS}  # what the switch does, and what it lets the client do
OFFERED = {TTYPE, NAWS}  # asked of the client at the start; SGA only when the client offers it
USER, PASSWORD = "admin", "secret-pw"
VERSION = "MIND-SW24 firmware 1.0.7 (telnetsim)"
LOCATION = "Ташкент, стойка 3"  # UTF-8 from a server that refused BINARY, as switches send it
SB_MAX = 64


class Events:
    """What a server saw, in order: (kind, value...) tuples, waited on from the suite's thread."""

    def __init__(self):
        self.items, self.changed = [], threading.Condition()

    def add(self, *item):
        with self.changed:
            self.items.append(item)
            self.changed.notify_all()

    def mark(self):
        with self.changed:
            return len(self.items)

    def of(self, kind):
        with self.changed:
            return [item[1:] for item in self.items if item[0] == kind]

    def wait(self, kind, value=None, since=0, timeout=60):
        """The first `kind` event from index `since` on (with `value` as its first field if given)."""
        deadline = time.monotonic() + timeout
        with self.changed:
            while True:
                for item in self.items[since:]:
                    if item[0] == kind and (value is None or item[1] == value):
                        return item[1:]
                left = deadline - time.monotonic()
                if left <= 0:
                    raise AssertionError(f"telnetsim: no {kind} {value or ''} in {timeout} s; saw {self.items[since:]}")
                self.changed.wait(left)


class Closed(Exception):
    pass


class Switch(socketserver.BaseRequestHandler):
    def setup(self):
        self.events = self.server.events
        self.ours, self.his, self.refused = set(OURS), set(OFFERED), set()  # offered at the start, taken as agreed
        self.state, self.cr, self.verb, self.sb = "data", False, 0, bytearray()
        self.inbox, self.decode = bytearray(), codecs.getincrementaldecoder("utf-8")("replace")
        self.size, self.ttype, self.asked, self.view, self.in_menu = None, None, False, "", False

    def send(self, data):
        self.request.sendall(data)

    def write(self, text):
        self.send(text.encode().replace(b"\xff", b"\xff\xff"))

    def option(self, verb, option):
        self.send(bytes([IAC, verb, option]))

    def fill(self, timeout=None):
        """Reads what came, through the protocol; False at the timeout."""
        self.request.settimeout(timeout)
        try:
            chunk = self.request.recv(4096)
        except socket.timeout:
            return False
        except OSError as error:
            raise Closed() from error
        if not chunk:
            raise Closed()
        self.events.add("bytes", chunk)
        for b in chunk:
            self.byte(b)
        return True

    def byte(self, b):
        if self.state == "data":
            if b == IAC:
                self.state = "iac"
            elif self.cr and b in (0, 10):  # CR NUL and CR LF are one Enter
                self.cr = False
            else:
                self.cr = b == 13
                self.inbox.append(b)
        elif self.state == "iac":
            self.state = "data"
            if b == IAC:
                self.inbox.append(IAC)
            elif b in VERBS:
                self.verb, self.state = b, "option"
            elif b == SB:
                self.sb, self.state = bytearray(), "sb"
            elif b in COMMANDS:
                self.events.add("command", COMMANDS[b])
                if b == 246:
                    self.are_you_there()
        elif self.state == "option":
            self.state = "data"
            self.negotiate(self.verb, b)
        elif self.state == "sb":
            if b == IAC:
                self.state = "sb-iac"
            elif len(self.sb) < SB_MAX:
                self.sb.append(b)
        elif self.state == "sb-iac":
            if b == SE:
                self.state = "data"
                self.subnegotiation(bytes(self.sb))
            else:
                self.state = "sb"
                if len(self.sb) < SB_MAX:
                    self.sb.append(b)

    def refuse(self, verb, option):
        # Once per option and verb: a client that asks again is not answered again.
        if (verb, option) not in self.refused:
            self.refused.add((verb, option))
            self.events.add("refused", VERBS[verb], option)
            self.option(verb, option)

    def negotiate(self, verb, option):
        self.events.add("option", VERBS[verb], option)
        if verb == DO:
            if option not in OURS:
                self.refuse(WONT, option)
            elif option not in self.ours:
                self.ours.add(option)
                self.option(WILL, option)
        elif verb == DONT and option in self.ours:
            self.ours.discard(option)
            self.option(WONT, option)
        elif verb == WILL:
            if option not in HIS:
                self.refuse(DONT, option)
            elif option not in self.his:
                self.his.add(option)
                self.option(DO, option)
            if option == TTYPE and not self.asked:
                self.asked = True
                self.send(bytes([IAC, SB, TTYPE, 1, IAC, SE]))
        elif verb == WONT and option in self.his:
            self.his.discard(option)
            self.option(DONT, option)

    def subnegotiation(self, data):
        if data[:1] == bytes([NAWS]) and len(data) == 5:
            self.size = (data[1] << 8 | data[2], data[3] << 8 | data[4])
            self.events.add("naws", *self.size)
            if self.in_menu:
                self.draw()
        elif data[:2] == bytes([TTYPE, 0]):
            self.ttype = data[2:].decode("ascii", "replace")
            self.events.add("ttype", self.ttype)

    def are_you_there(self):
        rows = self.size[1] if self.size else 24
        self.write(f"\x1b7\x1b[{rows};1H\x1b[2K[Yes]\x1b8" if self.in_menu else "\r\n[Yes]\r\n")

    def key(self):
        """The next character typed; an Enter is "\\r"."""
        while True:
            while self.inbox:
                text = self.decode.decode(bytes([self.inbox.pop(0)]))
                if text:
                    return text
            self.fill()

    def read_line(self, prompt, echo):
        self.write(prompt)
        self.events.add("state", prompt.rstrip(": ").lower())
        line = ""
        while True:
            c = self.key()
            if c == "\r":
                self.write("\r\n")
                return line
            if c in "\x7f\x08":
                if line:
                    line = line[:-1]
                    if echo:
                        self.write("\b \b")
            elif c.isprintable():
                line += c
                if echo:
                    self.write(c)

    def draw(self):
        cols, rows = self.size or (80, 24)
        width = max(30, min(cols, 60))
        lines = [f"Terminal: {self.ttype or '-'}", f"Window: {cols}x{rows}", f"Location: {LOCATION}", "",
                 "1  Port status", "2  Version", "q  Quit"]
        out = ["\x1b]0;mind-sw24\x07\x1b[m\x1b[2J\x1b[H", "\x1b[7m", " MIND-SW24 MANAGEMENT ".center(width), "\x1b[m",
               f"\x1b[3;1H\x1b(0l{'q' * (width - 2)}k\x1b(B"]
        for i, line in enumerate(lines):
            out.append(f"\x1b[{4 + i};1H\x1b(0x\x1b(B \x1b[1m{line.ljust(width - 3)}\x1b[m\x1b(0x\x1b(B")
        out.append(f"\x1b[{4 + len(lines)};1H\x1b(0m{'q' * (width - 2)}j\x1b(B")
        at = 6 + len(lines)
        if self.view == "version":
            out.append(f"\x1b[{at};1H\x1b[1;32m{VERSION}\x1b[m")
        elif self.view == "ports":
            out.append(f"\x1b[{at};1HPort  Link  Speed  VLAN")
            out.append(f"\x1b[{at + 1};1H1     \x1b[32mup\x1b[m    1000M  10")
            out.append(f"\x1b[{at + 2};1H2     \x1b[31mdown\x1b[m  -      10")
        out.append(f"\x1b[{at + 4};1HSelect: ")
        self.write("".join(out))
        self.events.add("drawn", cols, rows, self.view)

    def handle(self):
        self.events.add("state", "connected")
        try:
            self.send(bytes([IAC, WILL, ECHO, IAC, WILL, SGA, IAC, DO, TTYPE, IAC, DO, NAWS, IAC, DO, LINEMODE, IAC, WILL, STATUS]))
            deadline = time.monotonic() + 5  # the terminal's type and size, as a switch waits for them
            while (self.size is None or self.ttype is None) and time.monotonic() < deadline:
                self.fill(0.2)
            self.write("\r\n\r\nUser Access Verification\r\n\r\n")
            while True:
                user = self.read_line("Username: ", True)
                password = self.read_line("Password: ", False)
                if (user, password) == (USER, PASSWORD):
                    break
                self.events.add("state", "failed")
                self.write("\r\n% Authentication failed\r\n\r\n")
            self.events.add("login", user)
            self.in_menu = True
            self.events.add("state", "menu")
            self.draw()
            while True:
                c = self.key()
                if c in "12":
                    self.view = {"1": "ports", "2": "version"}[c]
                    self.draw()
                elif c in "qQ":
                    rows = self.size[1] if self.size else 24
                    self.write(f"\x1b[{rows};1H\x1b[2KBye.")
                    self.events.add("state", "bye")
                    return
        except Closed:
            self.events.add("state", "closed by the client")


class Line(socketserver.StreamRequestHandler):
    def handle(self):
        events = self.server.events
        events.add("state", "connected")
        self.wfile.write(b"220 telnetsim ready\r\n")
        while True:
            line = self.rfile.readline(1024)
            if not line:
                events.add("state", "closed by the client")
                return
            events.add("line", line)
            text = line.rstrip(b"\r\n")
            if text.upper() == b"QUIT":
                self.wfile.write(b"221 bye\r\n")
                events.add("state", "bye")
                return
            self.wfile.write(b"250 " + text + b"\r\n")


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


def serve(kind="switch", host="127.0.0.1", port=0):
    """Starts a `switch` or `line` server in a thread; its port is server.server_address[1], what it saw server.events."""
    server = Server((host, port), {"switch": Switch, "line": Line}[kind])
    server.events = Events()
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--line", action="store_true", help="the line protocol, for telnet --raw")
    parser.add_argument("--port", type=int, default=2323)
    args = parser.parse_args()
    server = serve("line" if args.line else "switch", port=args.port)
    print(f"telnetsim: {'line' if args.line else 'switch'} on 127.0.0.1:{server.server_address[1]}; Ctrl+C ends it", flush=True)
    try:
        while True:
            time.sleep(3600)
    except KeyboardInterrupt:
        server.shutdown()


if __name__ == "__main__":
    main()
