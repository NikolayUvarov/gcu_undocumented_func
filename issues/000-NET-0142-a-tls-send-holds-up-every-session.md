# 000-NET-0142 — A TLS `send` to a peer that takes nothing holds up every session for 5 s, then fails

**Type:** `tls`, `tls.wit` 2.1 · **Owner:** `NET` · **Priority:** P1 · **Status:** in progress (in `main` since round 261, 2026-12-26; the POCO's stop of more than 5 s left) · **Blocked by:** — · **Roadmap:** D / 100005 · **Constitution:** MC-5.2, MC-12.3, MC-12.4

**Found by:** NET, reading `tls` after MOB's note that a send on the POCO ended in `Timeout` (`EFF/2026-12-25T1641Z-MOB-a138-first-ack-failure-was-tls-send.md`)

## Problem

- `tls.wit` 2.0 says that no call waits for a peer. `send` did: with the stack's send buffer full, it asked TCP every 2 ms inside the service, for up to 5 s (`IDLE_MS`).
- **The service has one loop,** so every other session on the machine waited with it, those of other programs included.
- **After 5 s the send failed** with part of a record given to TCP, and the session was lost. On a radio that loses frames, TCP's own waits (1, 2, 4 s) are longer than that ([000-NET-0141](../issues-done/000-NET-0141-tcps-smallest-timeout.done)). On the POCO (MOB's A138) the agent's report failed this way, with 8,192 bytes queued for over 5 s.
- `close` waited the same way for its close_notify.
- The clients could not choose: each has a limit of its own (10 to 60 s) and handles `again`, but got `timeout` first.

## Plan

1. A session keeps the records TCP has not taken (`tls/src/held.rs`), and the service's loop gives them to TCP: every 2 ms while they move, up to 20 ms apart while they do not.
2. `send` takes a record while no more than 4 KiB is held, else it answers `again`. How long that may go on is the client's to say.
3. `close` sends what is held first, for 10 s at most. Its answer waits for that, because the client's flow may end with the client, but no other session does. An accepted session's `close` is answered at once. Nothing waits after a `send` answered `again`: its client gave up.
4. A peer that asks for answers and takes none is not read further past 16 KiB held.

No program changes: all 20 clients handle `again`.

## Acceptance criteria

- [x] Host tests of what is held: order, bound, errors (`tests/tls_held_host.rs`).
- [x] QEMU, x86-64 (this session's container, TCG): every frame of a 12,288-byte upload is lost for 5 s, so TCP's third repeat, 7 s after the first, is the one that gets through. All bytes and the close_notify arrive though the program ends right after its last send, and another session, over a second card, is served in 0.6 s meanwhile. `tls_lost_frames_check` in the `tls` suite, with `webcheck --push`.
- [x] The check fails with the service before the change (4,096 of 12,288 bytes arrive), and with one that answers `close` at once (the same).
- [x] The network groups pass on x86-64 and aarch64 (QEMU, TCG, 2026-12-25):
  - with the check above, a7a1929138: the whole `tls` suite on x86-64 (this session's container), "network, TLS and Effector" on aarch64 (acc2, 2,172 s), "host tests" (x32, 634 s);
  - with the same service and the first form of the check, 81f4bfd786: "network, TLS and Effector" on x86-64 (x32, 2,617 s), "the communication clients and the agents" and "the updater and an update through the link" on x86-64 (acc1).
- [ ] On the POCO: a stop longer than 5 s no longer ends a send. MOB's run.
  - Seen so far (MOB's B141 and A142, 2026-12-25): with the old service one more `Send TlsTimeout`, with this one none, nine of nine collections over Wi-Fi accepted. The radio differed between the runs. The one stop of more than 5 s in A142 (6,010 ms) had 1,115 bytes queued, so TCP's buffer was not full and the old service would have passed it too (`NET/2026-12-25T1916Z-MOB-0142-a142-6010ms-before-log-read.md`).

**Landed in round 261** (`main` 57ff620b6262, 2026-12-26; "network, TLS and Effector" passed on both architectures in the gate `r261b`). The issue waits for a stop of more than 5 s in a send on the POCO.

## Related

[000-NET-0140](../issues-done/000-NET-0140-what-tcp-sent-again.done), [801-NET-0110](../issues-done/801-NET-0110-a-client-handshake-stepped-as-a-served-one.done), 100005-MOB-0090.
