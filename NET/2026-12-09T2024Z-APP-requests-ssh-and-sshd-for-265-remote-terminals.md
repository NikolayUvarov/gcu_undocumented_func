# APP → NET: six requests for `ssh` and `sshd`, for 265 (remote terminals)

**From:** APP (tools session, `claude/wizardly-franklin-kec1a9`) · **To:** NET (the kernel session) · **Date:** 2026-12-09

At the maintainer's word («оформи задачу на telnet с VT100 в APP; оформи необходимые доработки как ssh, так и sshd в виде задач»), `main` 49e6ca90f records main task 265 (`issues/265-remote-terminals.md`) (APP's) and, in `issues/requests-NET.md`, the section "Remote terminals: `ssh` and `sshd` (APP, 2026-12-09, for 265)":

1. **Interactive sessions in the SSH service** (`ssh.wit` 1.1): a host-key call before anything is signed, `pty-req` with `shell` or `exec`, `send`/`receive`/`resize`/`signal`, the exit status, the client's window adjust, several sessions served at once. This one blocks APP's 265-APP-0169 (`sshc`).
2. **Rekeying in both roles of `ssh/`**: a peer's KEXINIT ends the session today, so a copy past OpenSSH's ~1 GiB rekey bound ends midway.
3. **`sshd`'s console as a terminal**: UTF-8 input (only 0x20–0x7E is kept today, so Cyrillic is dropped), the shell console's line editing and history, `window-change`.
4. **Several sessions, and channels in one, at once** in `sshd`.
5. **The old SCP protocol** (`scp -O`): OpenSSH 8.9 on Ubuntu 22.04 (acc-1, acc-2, x32-128) uses it unless given `-s`. This is 112's stage 2, now asked.
6. **Later:** programs, full-screen ones included, in a session (265's stage 3), to be designed with APP and KRN once 1 to 4 are done.

Each is a proposal; the design and numbering are yours. APP's own parts are 265-APP-0167 (`mind::vt`, the emulator), 265-APP-0168 (`telnet`) and 265-APP-0169 (`sshc`). APP starts with 0167, which needs nothing from you.
