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
- [x] In QEMU on aarch64 the lease comes within a second of the kernel's start.
- [x] The network groups pass on both architectures.

## Progress, 2026-12-25

Made on `claude/000-KRN-0446-a-windows-size-before-its-title` (522ce4ac37): `turn::look` in `netstack/src/turn.rs`, its test in `tests/network_budget_host.rs`, and the wait in the check. QEMU under TCG in every run.

- **The lease** on x32, aarch64, four boots: at uptime 0.216 to 0.236 s, 15 to 18 ms after the stack starts. Before, 1.03 s.
- **Passed at 522ce4ac37:**

| Group | Machine | Time |
|---|---|---|
| aarch64: network, TLS and Effector | x32-2 | 1980 s |
| aarch64: network above 4 GiB | x32-2 | 796 s |
| x86: network, TLS and Effector | x32 | 2660 s |
| the communication clients and the agents, x86 and aarch64 | x32, acc2 | 559 s, 504 s |
| aarch64: a release that loses the server, rolled back; the link; a developer's release; boot and fault containment | acc1 | 754 s, 261 s, 95 s, 174 s |

- **One failure, not of this change:** "x86: network, TLS and Effector" first stopped after 118 s on x32. A command's program had not started in 8 s, while a full aarch64 build ran beside it (load 78 on 32 processors). The guest waited for its IDE disk, which gave about 90 KiB in a second (the check's own dump of the tasks and drives). It is what [000-KRN-0349](../issues-done/000-KRN-0349-a-programs-start-beside-another-gate-lane.done) describes, and a gate builds before it tests. Alone, the group passed.
- **Not measured:** a board. A machine whose boot takes longer than a second had no such wait.

## Related

[264-NET-0118](../issues-done/264-NET-0118-socket-and-session-bounds-with-a-reserve.done), [000-KRN-0445](000-KRN-0445-blocks-zeroed-under-the-lock.md), [000-KRN-0419](../issues-done/000-KRN-0419-the-gate-under-reservations-and-its-stop-at-a-confirmed-failure.done).
