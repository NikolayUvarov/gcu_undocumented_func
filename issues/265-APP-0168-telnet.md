# 265-APP-0168 — `telnet`: a Telnet client on the VT100 emulator

**Type:** tools (new program `telnet/`, the shell) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-09) · **Blocked by:** [265-APP-0167](265-APP-0167-a-vt100-emulator-in-libmind.md) (the emulator) · **Main task:** [265](265-remote-terminals.md), stage 1 · **Roadmap:** track G, with track D · **Constitution:** MC-5.1, MC-7.1, MC-10.2, MC-10.3, MC-11.6, MC-11.11

## Problem

Network equipment (switches, routers, terminal servers for serial lines), old services and test benches still speak Telnet. A TCP port is also checked by hand by typing into it. MIND Core has no client for either.

## Plan

- **The program:**
  - `telnet HOST [PORT]`, port 23 by default; `HOST` is an IPv4 address or a name;
  - `telnet --raw HOST PORT` sends and shows bytes with no option negotiation, to check a port or talk to a line protocol (SMTP, HTTP, a serial server's raw port).
- **The network:** the program asks for `REQUEST_NETWORK`, and its flow grant decides what it reaches (MC-11.6, [docs/network/policy.md](../docs/network/policy.md)).
  - A host the policy names: `telnet 192.168.1.1 tcp 23`. A name also needs `telnet dns`.
  - A host it does not name: the program asks for the flow (`ask`, `socket.wit` 2.8), and the shell puts the question to the user. That part of the shell is asked in requests-APP.md for 000-NET-0049 and is this track's own.
  - Refused: the window says the policy refused it, and nothing is retried.
- **The protocol:** RFC 854 and 855.
  - IAC is doubled in data. A CR the user sends goes as CR LF, or CR NUL in the raw line mode.
  - **Options taken:**
    - ECHO (RFC 857) from the server;
    - SUPPRESS-GO-AHEAD (858) both ways;
    - BINARY (856) both ways, so UTF-8 passes unchanged;
    - NAWS (1073), the window's size sent again at each resize;
    - TERMINAL-TYPE (1091), answered `XTERM`, then `VT100`.
  - **Every other option** is refused (DONT or WONT), and its number is logged once a session.
  - BRK, IP, AO, AYT and EC are sent from the local prompt.
- **The screen:**
  - in a `wm` text window (`Terminal::open`), on the console without `wm`;
  - the emulator's cells drawn each time data come, with the cursor;
  - the title is `telnet HOST:PORT` and the remote title (OSC 0/2), with **PLAIN TEXT** shown in the status line all the time;
  - the scrollback with Shift+PgUp and Shift+PgDn.
- **The local prompt, Ctrl+]:** `close`, `send brk|ip|ao|ayt|ec`, `status` (host, port, options in force, bytes each way), `resume`, `help`.
- **Limits** (MC-5.1): the flow grant's term and volume; the emulator's bounds; at most 64 KiB read before the screen is drawn.
- **Its end:**
  - the server's close, a reset, or the grant's term or volume ending, each told in the window in its own words (MC-7.1);
  - the window stays until a key, with the last screen kept.
- **The log** (MC-10.3): `[TELNET] HOST:PORT CONNECTED`, the options refused, `[TELNET] HOST:PORT CLOSED BY THE SERVER, n BYTES IN, m OUT`. No data, nothing typed: passwords cross the line (MC-10.2).
- **Images:**
  - the program in `02_build.sh`'s list for x86 and aarch64;
  - `docs/tools/README.md` (both languages);
  - the shell's `help`.

  The loader's list is close to its bound on aarch64 ([000-KRN-0339](000-KRN-0339-the-loaders-list-holds-every-program.md)): if that is not done when this lands, the count is checked in the same commit.

## Acceptance criteria

- **Host tests** (`tests/telnet_host.rs`):
  - the option state machine against recorded server streams: a switch's login (WILL ECHO, WILL SGA, DO NAWS, DO TTYPE), a BusyBox `telnetd`, and a server that asks for every option;
  - IAC doubled both ways;
  - CR LF and CR NUL;
  - NAWS sent again on a resize;
  - an option refused once and not answered again (no loop).
- **A stand-in server** for the suites (`tests/telnetsim.py`, Python's standard library only): it negotiates as a switch does, asks for a login, echoes, and draws a full-screen menu with CSI sequences and line drawing.
- **QEMU, x86 and aarch64** (`tools` suite):
  - `telnet` reaches the stand-in through QEMU's network with a policy line naming it, logs in, and the screen's text matches the menu;
  - `telnet --dump FILE`, which writes the emulator's cells when the session ends, is how the suite reads the screen;
  - a resize sends NAWS, and the server's answer shows the new size;
  - without a policy line, and with the user's "no", the flow is refused and said so;
  - the server's close ends the session with its message;
  - the log holds the lines above and no typed text.

## Related

[265](265-remote-terminals.md), [265-APP-0167](265-APP-0167-a-vt100-emulator-in-libmind.md), [docs/network/policy.md](../docs/network/policy.md) (grants, the question at run time), [requests-APP.md](requests-APP.md) (the shell's question about a flow, for 000-NET-0049).
