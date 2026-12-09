# 265-NET-0115 — The old SCP protocol in `sshd` (`scp -O`), for OpenSSH 8.9's default

**Type:** `ssh/` (`server.rs`) · **Owner:** `NET` · **Priority:** P2 · **Status:** open (2026-12-09) · **Blocked by:** — · **Main task:** [265](265-remote-terminals.md), [112](112-our-own-ssh-server.md)'s stage 2 · **Constitution:** MC-5.1, MC-10.2, MC-11.4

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

- [ ] Host tests with `scp -O` both ways; a path outside the root and one under `data/ssh/` refused; `-r` refused with a message.
- [ ] QEMU (`tls` suite): `scp -O` into `data/` and back, equal SHA-256.

## Related

- [112](112-our-own-ssh-server.md): `sshd`'s stages.
- [265-NET-0112](265-NET-0112-rekeying-in-both-roles-of-ssh.md): large copies need rekeying.
