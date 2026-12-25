# 000-NET-0138 — The network stack looks for its cards when it starts, not at the machine's first whole second

**Type:** service (`netstack`), test · **Owner:** `NET` · **Priority:** P1 (it stopped round 259) · **Status:** in progress (2026-12-25) · **Blocked by:** — · **Roadmap:** II / 000 · **Constitution:** MC-5.2, MC-12.1

**Found by:** round 259's gate, "aarch64: network, TLS and Effector", twice (x32-2 and x32) at b043d09e3889

## Problem

- `socket_and_tls_reserve_check` (264-NET-0118) runs `netcheck` as its first network command and does not wait for the machine's address. In round 259 `netcheck` came before the lease and rightly said `NoNetwork`.
- `netstack` asks an absent card once a second and counted the first second from 0, the kernel's start. So however early the stack started, it first asked a card at uptime 1.0 s.
- [000-KRN-0445](000-KRN-0445-blocks-zeroed-under-the-lock.md) made programs start sooner, so the check came earlier and the lease did not.

| aarch64, x32, TCG, uptime | `main` 98291a28d5 | round 259's b043d09e38 |
|---|---|---|
| the stack starts | 0.33 s | 0.23 s |
| the card is found | 1.013 s | 1.003 to 1.009 s |
| the lease | 1.038 s | 1.028 to 1.032 s |
| `netcheck` gets its grant | 1.074 s | 0.912 to 0.932 s |
| the check alone, ten runs in a row | 10 pass | the last three fail; the others' results were not kept |

On `main` the check passed with 36 ms to spare. On two of the host's CPUs both builds pass 12 of 12: a slower boot hides the race.

## Plan

1. The stack asks each card at its first turn, then every second as before.
2. The check waits for the lease, as the other network checks do.

## Acceptance criteria

- [x] A host test: an absent card is asked at once, then each second.
- [ ] In QEMU on aarch64 the lease comes within a second of the kernel's start.
- [ ] The network groups pass on both architectures.

## Related

[264-NET-0118](../issues-done/264-NET-0118-socket-and-session-bounds-with-a-reserve.done), [000-KRN-0445](000-KRN-0445-blocks-zeroed-under-the-lock.md), [000-KRN-0419](../issues-done/000-KRN-0419-the-gate-under-reservations-and-its-stop-at-a-confirmed-failure.done).
