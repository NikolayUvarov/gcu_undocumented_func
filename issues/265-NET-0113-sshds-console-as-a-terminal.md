# 265-NET-0113 — `sshd`'s console as a terminal: UTF-8, line editing and history, `window-change`

**Type:** `ssh/` (`server.rs`) · **Owner:** `NET` · **Priority:** P2 · **Status:** open (2026-12-09) · **Blocked by:** — · **Main task:** [265](265-remote-terminals.md) · **Constitution:** MC-5.1, MC-7.1

APP's request of 2026-12-09 (`requests-NET.md`, "Remote terminals", 3).

## Problem

- `ssh/src/server.rs` keeps only ASCII 0x20–0x7E of a console's input. Cyrillic is dropped, and arrows, Home, End and Del arrive as stray bytes.
- There is no history, and `window-change` is not taken.

## Plan (NET's design)

- **UTF-8 input:** a line bounded in characters, not bytes; an invalid sequence dropped whole.
- **The shell console's line editing** (056): ←/→, Home/End, Del, Ctrl+←/→ by word, ↑/↓ through the session's history (32 lines), Esc clearing the line. The keys' VT100 and xterm sequences are read in a bounded state machine.
- **`window-change` taken,** and kept for 265's stage 3.
- **The editor lives in `ssh/` first.** Sharing it with the shell's console through `libmind` is proposed to APP, whose side the shell is; it is not taken here.

## Acceptance criteria

- [ ] Host tests with OpenSSH's client: a Cyrillic line reaches `Owner::command` whole; history and editing keys give the expected lines; a line at its bound takes no more.
- [ ] QEMU (`tls` suite): a directory with a Cyrillic name made over SFTP, then `ls` typed in a console with that name lists it.

## Related

- [112](112-our-own-ssh-server.md): `sshd`.
- [112-APP-0136](../issues-done/112-APP-0136-the-shell-takes-an-ssh-sessions-lines.done): the shell's side of a session's lines.
