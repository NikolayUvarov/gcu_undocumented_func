# 265-NET-0114 — Several sessions at once in `sshd`, and several channels in one

**Type:** `ssh/` (`server.rs`), `sshd` · **Owner:** `NET` · **Priority:** P2 · **Status:** open (2026-12-09) · **Blocked by:** — · **Main task:** [265](265-remote-terminals.md) · **Constitution:** MC-5.1, MC-5.2, MC-10.2

APP's request of 2026-12-09 (`requests-NET.md`, "Remote terminals", 4).

## Problem

- `sshd` takes one session at a time, and one channel in it.
- A console and a file copy cannot run side by side.
- OpenSSH's connection sharing (`ControlMaster`) opens a second channel, which is refused.

## Plan (NET's design)

- Up to 4 sessions at once, one per key by default; up to 4 channels in one session.
- 112's limits stay (connections a minute, bytes written, files open), counted per key and in all (MC-5.1, MC-5.2).
- A session past the bound is refused at once and logged; it does not wait.
- Each channel is logged as now: its kind, its end, its bytes (MC-10.2).

## Acceptance criteria

- [ ] Host tests: two channels in one connection, a console and `sftp`, both progressing.
- [ ] QEMU (`tls` suite): a console open while `scp` copies a file; a fifth session refused and logged.

## Related

- [112](112-our-own-ssh-server.md): `sshd` and its limits.
- [265-NET-0111](265-NET-0111-interactive-sessions-in-the-ssh-service.md): the client role's several sessions.
