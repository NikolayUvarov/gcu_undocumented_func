# 205-NET-0150 — A connection sends from 32 KiB under congestion control, not from 8 KiB without

**Type:** improvement (`netstack`) · **Owner:** `NET` (numbered by it, written by `DRV`: `DRV/2026-12-31T2106Z-NET-205-net-0149-and-0150-yes.md` on `internal-dev-messages`) · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** 205-NET-0151 · **Roadmap:** 205, 100 · **Constitution:** MC-5.2, MC-12.1, MC-12.3

## Problem

A TCP connection may have 8 KiB on its way unacknowledged, its send buffer. So an upload carries 8 KiB a round trip at most: about 160 KiB/s over a path of 50 ms, whatever the path could carry. The receive side had the same limit until 801-NET-0088.

The stack has no congestion control either (smoltcp's default). With 8 KiB that hurt nobody. With more it would.

## What was compared

`netbench` uploads of 8 MiB, downloads beside them as a check that nothing else changed. QEMU x86-64 with 4 CPUs (TCG) on LEG9, 2026-12-31 and 2027-01-01, its card on a `tap` interface and the server behind `netem`; the A733 (Orange Pi 4 Pro) with the same builds. smoltcp 0.14's Cubic does not build without the standard library (`powi`, `mul_add`), so Reno it is.

**A path of 50 ms that loses 1 %** (25 ms and 0.5 % each way), three rounds, the order changed every round; the median and the range, in s:

| Send buffer | Control | 8 MiB up |
|---|---|---|
| 8 KiB (before) | none | 60.6 (59.5 to 63.2) |
| 8 KiB | Reno | 71.4 (70.4 to 72.5) |
| 32 KiB | Reno | 32.7 (30.8 to 35.4) |
| 64 KiB | none | 14.9 (13.4 to 17.2) |
| 64 KiB | Reno | 27.8 (25.5 to 32.0) |
| 128 KiB | Reno | 35.7 (33.1 to 35.8) |

- 64 KiB without control is the quickest because it does not give way to anybody: NET's condition rules it out, as RFC 9293 (3.8.2) does.
- Reno at 1 % loss and 50 ms carries about 350 KB/s by its own formula, whatever the buffer. 64 KiB came to 302 KB/s, 32 KiB to 257.

**A narrow path** (2 Mbit/s, 10 ms each way, a queue of 100 packets), with pings beside an upload and two uploads at once:

| Send buffer | Control | Ping beside an upload of 2 MiB, mean / most (alone: 21.7 ms mean) | The upload |
|---|---|---|---|
| 8 KiB (before) | none | 28 / 37 to 40 ms | 9.9 to 10.0 s |
| 8 KiB | Reno | 28 / 36 to 38 ms | 9.7 to 10.1 s |
| 32 KiB | Reno | 113 / 140 to 142 ms | 8.9 s |
| 64 KiB | none | 204 to 210 / 271 to 278 ms | 8.8 s |
| 64 KiB | Reno | 210 / 271 to 277 ms | 8.8 s |
| 128 KiB | Reno | 217 to 220 / 541 ms | 8.8 s |

Two rounds of each. What stands in the queue of a slow path is what the sender may have on its way, so the wait of everybody else grows with the buffer: with 32 KiB by about 90 ms, with 64 by about 190. 8 KiB did not fill this path.

Two uploads of 2 MiB that start together there, three rounds; the time of each in s (the path carries both in 17.6):

| Send buffer | Control | First | Second | Third round |
|---|---|---|---|---|
| 8 KiB (before) | none | 17.1, 17.1 | 20.1, 20.0 | 21.8, 21.8 |
| 8 KiB | Reno | 17.3, 17.4 | 26.3, 25.7 | 20.3, 19.7 |
| 32 KiB | Reno | 16.5, 16.7 | 17.2, 16.9 | 18.6, 17.6 |
| 64 KiB | none | 16.4, 16.2 | 17.1, 16.8 | 16.4, 16.2 |
| 64 KiB | Reno | 15.5, 16.2 | 15.2, 16.1 | 17.2, 16.5 |
| 128 KiB | Reno | 19.4, 16.9 | 13.4, 16.3 | 10.9, 16.1 |

Up to 64 KiB the two share the path within 6 %; with 128 one of them may take a third more than its share.

**The A733's three cards:**

`netbench` uploads of 4 MiB, KiB/s, the median and the range (2026-12-31, images RI22 and RI23; the second also serves the stack's frame ring in `wlan`, 205-NET-0149). The server is a computer on Wi-Fi itself, so the whole path is measured.

| Send buffer | Control | By wire, RI22 | At 5 GHz, RI22 | At 5 GHz with the ring, RI23 | At 2.4 GHz, RI22 |
|---|---|---|---|---|---|
| 8 KiB (before) | none | 1592 (1580 to 1620) | 279 (273 to 301) | 864 (679 to 876) | 89, 107 |
| 32 KiB | Reno | 4009 (3528 to 4139) | 434 (425 to 438) | 1761, 1887 | 197 |
| 64 KiB | none | 5033 (5013 to 5584) | 464 (450 to 486) | 2246 (2238 to 2253) | 98, 239 |
| 64 KiB | Reno | 4897 (4556 to 5165) | 475 (455 to 484) | 2182 (2087 to 2276) | 176, 245 |
| 128 KiB | Reno | 5289 (5139 to 5539) | 484 (459 to 507) | 1671, 2315 | 168, 198 |

Downloads did not depend on it. With a kernel whose calls cost about half (000-KRN-0490 and 0491, RI26, the ring as in RI23) 32 KiB with Reno carried 4561 by wire and 2143 at 5 GHz, 64 KiB with Reno 5963 and 2798, 8 KiB 1857 and 985. The runs at 2.4 GHz are too few and differ too much to say more than that 8 KiB is the slowest.

## Plan

1. **32 KiB with Reno** for every connection, also for one a peer makes to a listening port, which may send as much. It gives four fifths of what 64 KiB gives at 5 GHz and by wire, more than twice what there was, and on a slow path others wait half as long as beside 64 KiB. It also fits the stack's memory as it is (2).
2. **Memory.** The stack's quota is 16 MiB and stays so. At the worst: 64 sockets of 128 and 32 KiB, 16 that are closing, 32 that listen with 8 and 32 KiB: 13.8 MiB. With 64 KiB it would be 17.3.
   - Within that quota the memory is never short. It can still be, as when the machine itself runs out of it.
3. **A connection made when memory is short gets 8 KiB,** for either buffer that cannot be had whole. If that cannot be had either, the call is answered `limit`. Before, the stack ended there, and every connection with it. The buffers are never taken from the last 128 KiB: the rest of the stack goes on with those, and the set of a card's sockets alone takes 60 KiB at once as it grows.
4. **The code's size:** Reno adds 8216 bytes to `netstack.elf`.

## Acceptance criteria

- [x] Host tests (`tests/listen_host.rs`): the buffers with memory, short of it and without it. Connections opened until the memory is spent: the last ones have less, the next is refused, every one of those there still carries data, the listening port too, and the room of one that ended serves a new one whole or smaller.
- [x] QEMU x86-64, 4 CPUs: `net` (56 PASS; the download over SFTP skipped, no `sshd` on the host), `slowradio` (3 PASS), `svckill`, in a tree of this change with 205-NET-0146, 0149, 550-NET-0147, 0148 and 500-ASR-0004's (2026-12-31).
- [x] The A733: `netbench` by wire, at 5 and at 2.4 GHz (above). A bench `netstack` chose the buffer by the server's port, so one boot compared them all; the change's own code on the board: with the final image.

## Related

[205-NET-0146](205-NET-0146-the-loop-woken-by-its-cards.md), 205-NET-0149 (what a frame costs over Wi-Fi), 801-NET-0088 and 801-NET-0092 (the receive buffer).
