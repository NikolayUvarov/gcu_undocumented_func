# 265 — Remote terminals: a VT100 emulator, `telnet` and an interactive `ssh`; `sshd`'s console as a terminal

**Type:** main task, tools · **Owner:** tools track (`APP`), with `NET` · **Priority:** P2 · **Status:** open (2026-12-09) · **Blocked by:** — · **Roadmap:** track G (user tools), with track D (network) · **Constitution:** MC-3.1, MC-5.1, MC-5.2, MC-7.1, MC-10.2, MC-10.3, MC-11.4, MC-11.6, MC-11.9, MC-11.11, MC-12.3, MC-12.4

**Asked by:** the maintainer, 2026-12-09: «оформи задачу на telnet с VT100 в APP; оформи необходимые доработки как ssh, так и sshd в виде задач».

## Problem

- **Nothing on MIND Core reaches another machine's console.**
  - The SSH client (`ssh/`, the service `ssh`, [351-NET-0026](../issues-done/351-NET-0026-the-ssh-protocol.done), [351-NET-0027](351-NET-0027-the-ssh-service.md)) reads files over SFTP for `download`. It opens no console.
  - There is no Telnet client.
  - Nothing shows a remote program's screen: `mind::tui::Terminal` draws cells, but nothing turns VT100 or xterm control sequences into cells.
- **Into MIND Core, `sshd` ([112](112-our-own-ssh-server.md)) gives a console of lines** (`ssh/src/server.rs`):
  - it keeps only ASCII 0x20–0x7E of what is typed, so Cyrillic is dropped; there are no arrows and no history;
  - `window-change` is not answered;
  - it serves one session at a time and one channel in it, so a console and a file copy cannot run side by side;
  - a peer's rekey ends the session ([112-NET-0071](../issues-done/112-NET-0071-the-ssh-servers-role-in-ssh.done)). OpenSSH's client asks for one after about 1 GiB with `chacha20-poly1305`, so a larger copy ends midway. The client role has the same limit;
  - OpenSSH 8.9 (Ubuntu 22.04, as on `acc-1`, `acc-2` and `x32-128`) copies with the old SCP protocol unless given `-s`, and `sshd` refuses it;
  - no program runs in a session, a full-screen one (`top`, `fm`, `edit`) least of all.

## Plan

### Stage 1: the clients (APP, with NET's service)

| Part | Task | Track |
|---|---|---|
| A VT100/xterm emulator in `libmind` (`mind::vt`): bytes in, cells and replies out, keys to bytes | [265-APP-0167](../issues-done/265-APP-0167-a-vt100-emulator-in-libmind.done) | `APP` |
| `telnet`: an RFC 854 client with option negotiation, on the emulator, in a `wm` window or on the console | [265-APP-0168](../issues-done/265-APP-0168-telnet.done) | `APP` |
| Interactive sessions in the SSH service (`ssh.wit` 1.1): the host key asked first, `pty-req` with `shell` or `exec`, data both ways, `window-change`, the exit status, several sessions served at once | [265-NET-0111](265-NET-0111-interactive-sessions-in-the-ssh-service.md) | `NET` |
| `ssh`, an interactive client (the program `sshc`): known hosts by the user's answer, the device key's login, the emulator | [265-APP-0169](../issues-done/265-APP-0169-an-interactive-ssh-client.done) | `APP` |

### Stage 2: `sshd` and `ssh/` (NET's)

- rekeying in both roles of `ssh/`: [265-NET-0112](../issues-done/265-NET-0112-rekeying-in-both-roles-of-ssh.done);
- the console as a terminal: UTF-8, line editing and history, `window-change`: [265-NET-0113](../issues-done/265-NET-0113-sshds-console-as-a-terminal.done);
- several sessions, and several channels in one, at once: [265-NET-0114](../issues-done/265-NET-0114-several-sessions-and-channels-in-sshd.done);
- the old SCP protocol, `scp -O` (112's stage 2, now asked): [265-NET-0115](../issues-done/265-NET-0115-the-old-scp-protocol-in-sshd.done).

### Stage 3: later (intention only)

- **Full-screen programs in an SSH session**, and on the UART:
  - a VT100 output for `mind::tui::Terminal` (`APP`);
  - a program's console carried by a session (`NET` and `KRN`);
  - the remote rule letting named programs run (`APP`'s shell).
- It is [265-NET-0116](265-NET-0116-programs-in-an-ssh-session.md), designed once stages 1 and 2 are done.

### What holds throughout

- **Flows only through grants** (MC-11.6). `telnet` and `sshc` ask for `REQUEST_NETWORK`. A private host needs a policy line naming it, or the user's answer at run time (`socket.wit` 2.8, 000-NET-0049).
- **Telnet is plain text.** The window says so, and anything typed, passwords too, crosses the network readable. The policy decides which hosts it reaches.
- **The remote side is untrusted.** The emulator parses its bytes in the client's own process, which holds its flow and its window only (MC-11.11). Every buffer is bounded (MC-5.1, MC-5.2), and the parser is fuzzed.
- **The device key stays in `keystore`** (MC-11.9). The SSH service parses the server's bytes and asks for each signature.
- **A connection that drops shows as dropped** (MC-7.1). Nothing is retried in silence.
- **The log** names each session's host, port, user and host key, its end and its bytes, never its data (MC-10.2, MC-10.3).

## Acceptance criteria

- [265-APP-0167](../issues-done/265-APP-0167-a-vt100-emulator-in-libmind.done), [265-APP-0168](../issues-done/265-APP-0168-telnet.done) and [265-APP-0169](../issues-done/265-APP-0169-an-interactive-ssh-client.done) done, each with its own criteria.
- NET's requests numbered (265-NET-0111 to 0116, 2026-12-09), and stage 2's done. Stage 3 stays an intention until it is asked.
- `docs/tools/README.md` (both languages) describes `telnet` and `ssh`, and `docs/network/services.md` (NET) `sshd`'s new console.

## Related

[112](112-our-own-ssh-server.md), [351-NET-0004](351-NET-0004-ssh-client.md), [351-NET-0027](351-NET-0027-the-ssh-service.md), [112-APP-0136](../issues-done/112-APP-0136-the-shell-takes-an-ssh-sessions-lines.done), [054](../issues-done/054-tui-library.done) (`mind::tui`), [088](../issues-done/088-text-window-manager.done) (`wm`'s text windows), [000-KRN-0339](../issues-done/000-KRN-0339-the-loaders-list-holds-every-program.done) (two more programs on the disk).
