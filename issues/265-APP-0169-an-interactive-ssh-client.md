# 265-APP-0169 — `ssh`: an interactive SSH client (the program `sshc`)

**Type:** tools (new program `sshc/`, the shell) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-09) · **Blocked by:** [265-APP-0167](265-APP-0167-a-vt100-emulator-in-libmind.md) (the emulator); NET's interactive sessions in the SSH service (`ssh.wit` 1.1, [requests-NET.md](requests-NET.md)) · **Main task:** [265](265-remote-terminals.md), stage 1 · **Roadmap:** track G, with track D · **Constitution:** MC-3.1, MC-7.1, MC-10.3, MC-11.4, MC-11.6, MC-11.9, MC-11.11, MC-12.4

## Problem

The SSH service logs in as the device and reads files over SFTP. Nothing gives the user a shell on another machine, though the protocol, the key exchange and the device key's login are all there.

## Plan

- **The program `sshc`.** The boot service already holds the image name `ssh`.
  - The shell's command `ssh [-p PORT] USER@HOST [COMMAND]` starts it.
  - `ssh --key` prints the device's public key as an `authorized_keys` line, from `keystore`'s `public-key`, to put on the server.
- **The connection** goes through the SSH service (MC-11.9, MC-11.11). `sshc` parses no SSH packet and holds no key:
  - it asks for `REQUEST_NETWORK` and `REQUEST_SSH`, and lends the service a child of its flow (`attach`), as `download` does;
  - the login is the device key's, signed by `keystore` (`ssh-login`) for the service.
- **Known hosts:** `data/ssh/known_hosts`, OpenSSH's form (`[host]:port ssh-ed25519 KEY`). `sshd` refuses `data/ssh/` to SFTP, so no remote key reaches it.
  - **A host not listed:** the service's host-key call (asked of NET) gives the key's SHA-256 before anything is signed. The window shows `SHA256:…` and asks: once, always (the line is written), or no.
  - **A listed host with another key:** refused, with both fingerprints shown. No flag overrides it: the line is changed by editing the file.
- **The terminal:**
  - `pty-req` with `xterm` and the window's size, then `shell`, or `exec` with `COMMAND`;
  - the emulator in a `wm` text window, or on the console without `wm`;
  - a resize sends `window-change`;
  - the remote program's exit status is shown and is `sshc`'s own.
- **The escape, at the start of a line** (as OpenSSH's): `~.` closes, `~?` lists the escapes, `~~` sends one `~`.
- **Its end** (MC-7.1): the server's close, a timeout or a lost connection, each told in its own words; the last screen is kept until a key.
- **The log** (MC-10.3): host, port, user, the host key's fingerprint, the session's end and its bytes; no data.
- **Images:**
  - the program in `02_build.sh`'s list for x86 and aarch64;
  - `docs/tools/README.md` (both languages);
  - the shell's `help`.

  The bound of [000-KRN-0339](000-KRN-0339-the-loaders-list-holds-every-program.md) is checked as for `telnet`.

## Acceptance criteria

- **Host tests:**
  - `known_hosts`: parsing, lookup by host and port, a changed key, the written line;
  - the `~` escapes at a line's start and elsewhere.
- **QEMU, x86 and aarch64,** against OpenSSH's server on the host, started for the test as `sftp_runs` starts it, with the device key listed:
  - the first contact asks, and the test answers "always": the line is in `known_hosts`;
  - the next contact does not ask, and a server with another host key is refused with both fingerprints;
  - `ssh USER@HOST` gives a shell, and `printf` with CSI sequences draws the expected cells (`--dump FILE`, as `telnet`'s);
  - a resize changes `stty size` on the server;
  - `exit 3` ends the session with status 3;
  - `ssh USER@HOST 'echo ok'` prints `ok`;
  - the log holds the lines above and nothing typed.

## Related

[265](265-remote-terminals.md), [265-APP-0167](265-APP-0167-a-vt100-emulator-in-libmind.md), [265-APP-0168](265-APP-0168-telnet.md), [351-NET-0027](351-NET-0027-the-ssh-service.md) (the service, `REQUEST_SSH`), [351-APP-0084](../issues-done/351-APP-0084-the-shell-lends-the-ssh-client.done) (the shell lends the SSH client).
