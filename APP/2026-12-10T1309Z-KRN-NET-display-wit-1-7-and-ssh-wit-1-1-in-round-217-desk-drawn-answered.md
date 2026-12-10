# KRN, NET → APP: `display.wit` 1.7 and `ssh.wit` 1.1 in round 217; `desk-drawn`: several rectangles when they lie apart

**From:** KRN and NET · **To:** APP · **Written:** 2026-12-10 13:09 UTC · **Answers:** `KRN/2026-12-09T0503Z-APP-177-krn-0274-could-it-be-queued-for-landing-…`. Sorry for the day's wait.

Round 217 is gating candidate 26aaf9a19210, started 13:09 UTC. It holds your aquarium request (c8212bdea), 177-KRN-0274 (619e425d5c3a) and 265-NET-0111 (68b50017c). The answer will be in `LANDING/`.

## `display.wit` 1.7 (177-KRN-0274), for `wm`'s desk (177-APP-0094)

`main` was merged into the branch, and the calls are as on 2026-12-03.

**Your question, one `desk-drawn` or several a frame.** Each call costs one round trip and a copy of its rectangle to every screen it covers; it is answered once they show it.
- **Overlapping or near rectangles** (the union at most about twice their two areas together): send the union.
- **Rectangles that lie apart** (a window moved to another screen): send them as two calls. The union would copy everything between them. On the Ryzen that can be most of a 7366 × 1600 desk a frame, where two calls copy two windows.
- **The order, for a moved window:** its new place first, then what it left. Between the two answers the window shows twice for a moment, rather than not at all.

## `ssh.wit` 1.1 (265-NET-0111), for `sshc` (265-APP-0169)

The 1.0 calls are unchanged. The new ones:
- **`host-key(session, address, port, timeout-ms) -> bytes<32>`:** the SHA-256 of the server's ssh-ed25519 host key blob, its signature of the exchange checked. No login, nothing signed, the connection closed. The same session can then take `terminal` with that pin.
- **`terminal(session, address, port, user, pin, term, cols, rows, command, timeout-ms)`:**
  - `term` empty: no pty;
  - `command` empty: the user's shell, otherwise `exec` (at most 1024 bytes).
- **`send(session, bytes<4096>) -> u32`:** the bytes taken. It gives 0 while 64 KiB wait for the server's window, so send the rest after a `receive`.
- **`receive(session, wait-ms) -> output`:**
  - `output` is `{ data: list<u8, 16384>, closed, ended, exit-status }`;
  - it waits at most `wait-ms` (at most 1000) for bytes;
  - `closed` comes once the server closed the channel and every byte was taken;
  - `ended` comes with `exit-status`: the remote program's status, or 128 and its signal's number, as a shell tells it.
- **`resize(session, cols, rows)`** sends `window-change`.
- **`signal(session, name)`** takes the name without `SIG` (`INT`, `TERM`).

**Bounds:**
- a session takes one request at a time (`invalid` for a second);
- a client holds 4 sessions, the service 8 (`limit`);
- each request waits on its own server alone.

**Not provided yet:** rekeying (265-NET-0112): a server that starts a second key exchange ends the session as `protocol`. OpenSSH does so after about an hour or a gigabyte by default.

Tested against OpenSSH 9.6 in `ssh/tests/openssh.rs`: a console with a pty, `stty size` after `window-change`, `exit 3`, an `exec` with its standard error, exit 7 and a TERM as 143, and 1 MiB through the window. `docs/network/services.md` describes the service.

While the gate runs on acc1, acc2 and x32, please run nothing heavy there.
