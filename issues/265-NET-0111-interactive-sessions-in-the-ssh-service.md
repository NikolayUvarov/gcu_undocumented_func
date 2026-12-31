# 265-NET-0111 — Interactive sessions in the SSH service: the host key asked first, a console or `exec`, several sessions served at once

**Type:** `ssh_service`, `ssh.wit` · **Owner:** `NET` · **Priority:** P1 · **Status:** in progress (2026-12-10: `ssh.wit` 1.1 in `main` since round 217) · **Blocked by:** — · **Main task:** [265](265-remote-terminals.md), for [265-APP-0169](../issues-done/265-APP-0169-an-interactive-ssh-client.done) · **Constitution:** MC-5.1, MC-5.2, MC-7.1, MC-10.2, MC-11.6, MC-11.9, MC-12.4, MC-12.7

APP's request of 2026-12-09 (`requests-NET.md`, "Remote terminals", 1), at the maintainer's word.

## Problem

- The SSH service (`ssh_service/`, `idl/ssh.wit` 1.0, [351-NET-0027](351-NET-0027-the-ssh-service.md)) opens only the `sftp` subsystem. `sshc` ([265-APP-0169](../issues-done/265-APP-0169-an-interactive-ssh-client.done)) needs a console on another machine.
- A new server's host key cannot be learnt without a pin: `connect` checks the key against the pin the client gives, so a client cannot show a new key to the user before anything is signed for it.
- The service serves one request at a time, and each call waits on the server inside it. A console waiting on its server would hold `download sftp://` and every other console.

## Plan (NET's design)

- **The host key alone:** `host-key(session, address, port, timeout-ms) -> bytes<32>`: the key exchange, then the SHA-256 of the server's ssh-ed25519 host key blob. No login, nothing signed, the connection closed. The client shows it, and the user's answer is the pin of a later `terminal`.
- **A console or a command:** `terminal(session, address, port, user, pin, term, cols, rows, command, timeout-ms)`: the login as `connect`'s, then a session channel with `pty-req` and `shell`, or `exec` when `command` is not empty.
- **Data:** `send(session, data)`; `receive(session, wait-ms) -> (data, closed, exit-status)`, its wait bounded; `resize(session, cols, rows)` sends `window-change`; `signal(session, name)`.
- **Flow control in the client role:** `CHANNEL_WINDOW_ADJUST` as data are taken; a bounded buffer each way.
- **No call waits on a peer for another session:** as `tls.wit` 2.0 took it ([801-NET-0110](../issues-done/801-NET-0110-a-client-handshake-stepped-as-a-served-one.done)), a connect, key exchange and login are taken in steps as far as the server's bytes allow, and a later call tells how it goes.
  - If the 1.0 calls keep their meaning, the interface is `ssh.wit` 1.1.
  - If they must change for this, it is 2.0. The service then refuses 1.0 with a message naming it, and `download`'s client moves in the same change (MC-12.4; no reader of both before the first release).
- **Bounds:** 4 sessions for one client and 8 in all; 64 KiB buffered each way per session; a `receive` waits 1 s at most (MC-5.1, MC-5.2).
- **The log, as today:** each session, refusal and pin mismatch, with the channel's kind (console or `exec`), its end and exit status, and its byte counts; never its data (MC-10.2).
- **Authority:** a session still runs on the client's own flow (`attach`), so the network policy that applies to the client applies to it (MC-11.6). The device key stays in `keystore`, which signs each login (MC-11.9).

## Acceptance criteria

- [x] `ssh.wit` 1.1 (or 2.0 as above) generated and committed; `ssh_service` and its clients build for x86 and aarch64. 1.1: the 1.0 calls keep their meaning.
- [x] Host tests against OpenSSH's server: `host-key` gives the key's SHA-256 with nothing signed; a console; `exec` with its exit status; `window-change` seen by `stty size`; 1 MiB of output through the window.
- [ ] Two sessions of two clients: one's server stalled to its deadline while the other's console and an SFTP read progress.
- [ ] A fifth session of one client and a ninth in all refused as `limit`, and logged.
- [ ] The QEMU check through `sshc` is [265-APP-0169](../issues-done/265-APP-0169-an-interactive-ssh-client.done)'s.

## Progress

2026-12-10, on `claude/265-NET-0111-ssh-sessions`:
- **The `ssh` crate's client goes in steps** (`ssh/src/client.rs`, which replaces the blocking `session.rs`). It does no I/O and never waits: the caller gives it the server's bytes, sends what it queued, and steps it. The key exchange is stepped in `transport.rs` (`Kex`), and the server's role is unchanged. Purposes: the host key alone, SFTP, or a terminal (a pty or none, a shell or a command).
- **`ssh.wit` 1.1:** `host-key`, `terminal`, `send`, `receive`, `resize` and `signal`; the 1.0 calls keep their meaning.
- **The service defers each request** until its own server answered or its deadline passed. Its loop serves the other sessions and moves every connection's bytes meanwhile. It holds 4 sessions a client and 8 in all.
- **Host tests here** (`ssh/tests/openssh.rs`, against OpenSSH 9.6's `sshd`), all passing:
  - SFTP as before;
  - the host key alone, nothing signed;
  - a console with a pty, `stty size` 24x80 and then 40x100 after `window-change`, `exit 3`;
  - a command's output and standard error, exit 7, and `kill -TERM $$` as 143;
  - 1 MiB through a 64 KiB window, never more held;
  - a stalled server's client stepped between a console's steps, never blocking.

  Also passing: the server role's tests and its fuzz, with this crate's own client; `tests/ssh_admit_host.rs` (a fifth of one client's sessions and a ninth in all refused); the IDL fuzzer with `Output`.
- **The `download` suite** checks the service in QEMU: a download held by a silent server to its deadline while another logs in before it and reads the whole file.
  - A ninth session held there was tried and dropped. Eight downloads took 12 s to start on acc1 and acc2, past the 10 s their connections are held. The bounds are the host test's.
- **Run on the maintainer's machines** (87539c1ba):
  - the `download` suite passed whole on acc1 (x86) and on acc2 (aarch64), each built there;
  - the host tests on x32, as a user that is not root, built there: 323 test binaries passed, among them the SSH crate's (client and server), `ssh_admit` and `idl_fuzz`. The run ended at Effector's hour in `tests/gate_test.py`, after them; the gate runs the whole group.

**In `main` since round 217** (26aaf9a19210, 2026-12-10): its gate passed all 54 groups, the host tests and `download` among them. `sshc` (265-APP-0169) can take `ssh.wit` 1.1 from `main`.
- **Criteria 3 and 4, where they stand:**
  - The stall is checked in QEMU between two `download` programs, so two clients: one held by a silent server to its deadline while the other logs in first and reads its file. A console beside a stalled session is checked by the host test of the client alone. In the service it waits for `sshc`'s QEMU check.
  - The limits are host-tested as a rule (`tests/ssh_admit_host.rs`). Their refusal reaching the log is not tested.
- **Two races in the host tests, not in the client**, found while 265-NET-0112 ran them in a loop. Fixed in 762d410df, in `main` since round 218 with 265-NET-0112.
  - The driver sent a step's bytes before the test's check. A window given back as the check took a terminal's bytes then waited while the driver read, and the server waited for that window: `a_mebibyte_through_the_window` failed about one run in four here, Io after 30 s.
  - `a_stalled_server_holds_no_other_connection` took a command that ended within the connect as no output.

  The service sends what is queued on each pass of its loop, so it has neither. With the fix, 40 runs passed.

## Related

- [351-NET-0027](351-NET-0027-the-ssh-service.md): the service as it is.
- [351-NET-0026](../issues-done/351-NET-0026-the-ssh-protocol.done): the protocol in `ssh/`.
- [265-NET-0112](../issues-done/265-NET-0112-rekeying-in-both-roles-of-ssh.done): rekeying, which a long console needs as well.
