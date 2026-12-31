# 265-NET-0114 — Several sessions at once in `sshd`, and several channels in one

**Type:** `ssh/` (`server.rs`), `sshd` · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (made on 2026-12-30; every criterion met on x86-64; closes when the round's gate has run it) · **Blocked by:** — · **Main task:** [265](265-remote-terminals.md) · **Constitution:** MC-5.1, MC-5.2, MC-10.2

APP's request of 2026-12-09 (`requests-NET.md`, "Remote terminals", 4).

## Problem

- `sshd` takes one session at a time, and one channel in it.
- A console and a file copy cannot run side by side.
- OpenSSH's connection sharing (`ControlMaster`) opens a second channel, which is refused.

## Plan (NET's design)

- Up to 4 sessions at once, 3 of them with one key; up to 4 channels in one session. (Changed on 2026-12-30: one per key would refuse a copy beside a console with the same key, which is this issue's problem. Three of four leave one for another key, MC-5.2.)
- 112's limits stay (connections a minute, bytes written, files open), each for one session; with the number of sessions they bound a key and the whole (MC-5.1, MC-5.2).
- A session past the bound is refused at once and logged; it does not wait.
- Each channel is logged as now: its kind, its end, its bytes (MC-10.2).

## Acceptance criteria

- [x] Host tests: two channels in one connection, a console and `sftp`, both progressing.
- [x] QEMU (`tls` suite): a console open while `scp` copies a file; a fifth session refused and logged.

## Related

- [112](112-our-own-ssh-server.md): `sshd` and its limits.
- [265-NET-0111](265-NET-0111-interactive-sessions-in-the-ssh-service.md): the client role's several sessions.

## Progress

2026-12-30, on `claude/265-NET-0114-several-sessions-and-channels` (over [265-NET-0115](265-NET-0115-the-old-scp-protocol-in-sshd.md), which changed the same places):

- **The server's role in steps,** as the client's since 265-NET-0111: `ssh::server::Session` does no I/O and never waits. It takes the client's bytes, queues its own, and `step` goes as far as both allow. `server::serve`, which waited, is gone, and so is the transport's waiting `accept`.
  - `sshd` serves all its connections from one task, each in turn. No threads: `mind::fs` and the shell's client are one task's.
- **Channels.** What a channel's client sent waits within its window (512 KiB, 2 MiB before) until the channel's own output has gone, so one that does not read holds no other. A step does one piece of each channel's work: a console line, an SFTP request, a part of a copy.
  - A client that sends past its window loses the connection. Many small messages waiting are joined.
  - An SFTP handle is the channel's that opened it, and a channel's end closes its files. Until now a session's files stayed open to its end.
- **Limits in `sshd`:** 4 sessions, 3 with one key, and 2 connections taken that have yet to log in, the next ones waiting in the listener's queue. The last is new: one connection that never logged in used to hold the only session for 30 s. Refusing the third at once was tried first: of three `ssh` started together one failed, so they wait.
- **A refusal** past the limits comes after the key's signature was checked, so only its holder learns how many are open.

**Checked on the host** (this cloud container, x86-64 Linux, OpenSSH's client):
- `several_channels_in_one_connection`: with `ControlMaster`, a console runs lines all through two copies of 20 000 000 bytes, one over each protocol, in one connection with one login.
- `channels_are_bounded_and_keep_to_themselves`: a fifth channel refused, a file of one channel out of the other's reach, data past the window ending the connection.
- The rest of `ssh/tests` over the stepped session, with the fuzzer at four seeds.

**In QEMU** (x86-64, TCG, 4 CPUs, this container; an image built on 2026-12-30 at 06:40 UTC, before round 262 landed, with the kernel of 000-KRN-0277 and this branch's `sshd`): the `sshd` suite passes, 2026-12-30, 12:30 UTC. Not run yet: aarch64, one CPU, and the whole `tls` suite; the gate runs them.
