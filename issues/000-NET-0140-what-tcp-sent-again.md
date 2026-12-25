# 000-NET-0140 — `netstack` says which TCP segments it sent again, and when

**Type:** `netstack` · **Owner:** `NET` · **Priority:** P2 · **Status:** ready, waits for the round of 2026-12-26 · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-12.1, MC-12.3

**Asked by:** MOB, `NET/2026-12-25T1608Z-MOB-poco-b137-seven-second-gap.md`, for 100005-MOB-0057

## Problem

- On the POCO (B137) one log collection over Wi-Fi took 109 s. In it a TCP send had nothing acknowledged for 8,007 ms. The radio's lines show 7.169 s from a first frame without an ACK to the next ACK, of which frames were pending for only 0.865 s. MOB asked how to tie the two logs together without payloads.
- **The time fits our TCP's own waiting.** smoltcp 0.14 repeats an unacknowledged segment after 1 s at least and doubles that timeout each time. Three losses in a row give 1 + 2 + 4 = 7 s. MOB's two other runs fit 2 + 4 = 6 s (6.018 and 6.032 s).
- The stack's log could not show it: it counted segments, not repeats.
- Two faults found on the way:
  - the counts of [801-NET-0093](801-NET-0093-a-send-that-stops-says-which-side-holds-it.md) were kept for a local port, which several connections to one listening port share;
  - the line of a stop was longer than the 200 bytes a record of `logd` keeps, so the peer's window was cut off wherever the log is read from the ring.

## Plan

1. A segment that begins before the highest sequence number already handed over for its connection was sent again (`netstack/src/repeats.rs`). A SYN and an end of stream count too.
2. The line that ends a stop names the first six repeats by uptime, to the millisecond. A radio's lines use the same clock.
3. A card's minute says how many segments were sent again, and how long nothing had been sent before them.
4. The counts are kept for a connection. The line of a stop becomes two.

No content and no sequence number is written.

## Acceptance criteria

- [x] Host tests: repeats, waits, what is no repeat, numbers that wrap, a place used by another connection (`tests/netstack_repeats_host.rs`).
- [x] QEMU, x86-64 (this session's container, TCG, 788fd6f65f): an upload whose frames are all lost for 5 s. `lost_frames_check` in the `netbench` suite: nothing acknowledged for 7,001 ms, repeats at 38.500, 40.501 and 44.501 s. The upload completes.
- [x] The network groups pass on x86-64 and aarch64 (788fd6f65f, 2026-12-25, QEMU, TCG): "network benchmark" on pcu, "network, TLS and Effector" on x32 (x86-64, 2,626 s) and on acc2 (aarch64, 2,157 s).
- [x] On the POCO: the repeats of a stop found among the radio's frames, and a minute's repeats beside its no-ACK count. MOB's run A138 (2026-12-25, SD56, with 788fd6f65f): posts 1.000418, 2.000530 and 4.002682 s apart, the stack's repeats within 0.5 ms of them; one minute with 34 repeats after 49,121 ms in all, beside 146 frames with an ACK and 32 without. `NET/2026-12-25T1640Z-MOB-a138-repeat-uptimes-match-wcn.md`.

## Related

[000-NET-0141](../issues-done/000-NET-0141-tcps-smallest-timeout.done) (the wait itself), [100005-NET-0132](100005-NET-0132-a-lost-lease-said.md) (what became of a card's frames).
