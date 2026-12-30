# 265-NET-0115 — The old SCP protocol in `sshd` (`scp -O`), for OpenSSH 8.9's default

**Type:** `ssh/` (`server.rs`) · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (made on 2026-12-30; every criterion met on x86-64; closes when the round's gate has run it) · **Blocked by:** — · **Main task:** [265](265-remote-terminals.md), [112](112-our-own-ssh-server.md)'s stage 2 · **Constitution:** MC-5.1, MC-10.2, MC-11.4

APP's request of 2026-12-09 (`requests-NET.md`, "Remote terminals", 5); 112's stage 2, which the maintainer now asks for.

## Problem

- OpenSSH 8.9, Ubuntu 22.04's (on `acc-1`, `acc-2` and `x32-128`), uses the old SCP protocol by default.
- So `scp file mind@machine:` fails there without `-s`: `sshd` refuses the `exec` of `scp`.

## Plan (NET's design)

- `exec` of `scp -t PATH` and `scp -f PATH`, for a key with the `files` right, within SFTP's root (`data/`; `data/ssh/` refused).
- Files only: no `-r` at first. Times and modes are not kept: `-p`'s `T` line is taken and ignored, as SFTP's `SETSTAT` is now.
- Every line and file length bounded; a path is normalized as SFTP's, and one outside the root is refused.
- The same limits and log as SFTP.

## Acceptance criteria

- [x] Host tests with `scp -O` both ways; a path outside the root refused; `-r` refused with a message. (`data/ssh/` is refused by `sshd`'s files, not by `ssh/`: `ssh/tests/keys.rs` has its rule, and the QEMU check the refusal.)
- [x] QEMU (`tls` suite): `scp -O` into `data/` and back, equal SHA-256.

## Related

- [112](112-our-own-ssh-server.md): `sshd`'s stages.
- [265-NET-0112](265-NET-0112-rekeying-in-both-roles-of-ssh.md): large copies need rekeying.

## Progress

2026-12-30, on `claude/265-NET-0115-the-old-scp-protocol` (over [265-NET-0113](265-NET-0113-sshds-console-as-a-terminal.md), which changed the same places):

- **`ssh/src/scp.rs`,** the far side of `scp -t PATH` and `scp -f PATH`, over the same `Files` as SFTP. An `exec` of it goes there for a key with the `files` right, with or without the console's.
- **Taking files:** a line's length, the name (one name: no `/`, `.` or `..`) and the bytes against the length given are checked. An error is a line the client prints, and the session's exit status is 1. `-d` and several files want a directory.
- **Giving a file:** one that became shorter meanwhile is filled up with zeros, as the length is given first, and named as failed.
- **The path** is taken as a shell would read it: quotes and backslashes are taken off, nothing is expanded. OpenSSH's client compares the name it gets with what it asked for by backslashes alone, so a name with a space is asked for as `my\ file`.
- **`-r`** is refused with a message that names `scp -s`.

**Checked on the host** (this cloud container, x86-64 Linux, OpenSSH's client):
- `files_with_the_old_scp_protocol`: 5 000 000 bytes and an empty file both ways, names in Cyrillic and with spaces, two files into a directory, and each refusal's text.
- `the_old_protocols_lines_are_checked`: lines OpenSSH would not send.
- The fuzzer runs both directions among its scripts.

**In QEMU** (x86-64, TCG, 4 CPUs, this container; an image built on 2026-12-30 at 06:40 UTC, before round 262 landed, with the kernel of 000-KRN-0277 and this branch's `sshd`): the `sshd` suite passes, 2026-12-30, 12:30 UTC. Not run yet: aarch64, one CPU, and the whole `tls` suite; the gate runs them.
