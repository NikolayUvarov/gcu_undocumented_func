# 205-NET-0149 — `wlan` asks a FullMAC radio only when there is something to ask for, and serves the stack's frame ring

**Type:** improvement (`wlan`) · **Owner:** `NET` (numbered by it, written by `DRV`: `DRV/2026-12-31T2106Z-NET-205-net-0149-and-0150-yes.md` on `internal-dev-messages`) · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** 205-NET-0151 · **Roadmap:** 205, 100 · **Constitution:** MC-2.11, MC-6.4, MC-12.1, MC-12.3

## Problem

Over the A733's Wi-Fi `netstack` reaches its limit for the card, 2000 ms in 5 s, while `netbench` runs: each frame costs it 1.3 to 2.4 ms in calls to `wlan`. The radio itself is not the limit then.

**Where the time goes** (Orange Pi 4 Pro, image RI20, 2026-12-31: 802.11ac at 5 GHz on 80 MHz, 205-DRV-0198, with counters in both services). One minute of `netbench`, in `wlan`:

| Calls to the radio's service | How many | Together | Each |
|---|---|---|---|
| A frame sent | 7246 | 2.1 s | 296 µs |
| A frame taken | 15839 | 3.8 s | 237 µs |
| An ask for a frame that found none | 16024 | 3.9 s | 244 µs |
| An ask for an event, nearly none of which found one | 20012 | 5.8 s | 289 µs |

- **62 % of the 15.6 s went into asks that found nothing.** Every frame sent marked the radio as due, so an ask for an event and one for a frame followed it. While frames came, each turn asked for an event first.
- **The radio's service does little in a call:** in the same minute a send took it 118 µs, a frame handed over 64 µs, a look at an empty card 5 µs.
- **What a call costs on this board** (image RI23, 2026-12-31, medians of 4000 calls between two threads of one program): 43 µs bare, 211 µs with a buffer that receives a frame, 213 µs with one that sends 1514 bytes. So the buffer costs about 170 µs of each call, and a frame through `wlan` is two such calls. What the kernel spends there is 000-KRN-0490 to 0492's.

## Plan

NET's conditions are in the message named above.

1. **Ask only when there is something to ask for.** A thread holds the radio's `wait` (205-NET-0146), which answers once a frame or an event is there. So:
   - a frame sent no longer makes the radio due while that thread waits in the driver and its `wait` has answered before;
   - a joined station asks for an event when the `wait` answered for one alone, after a request that may cause one, after another event, and otherwise once in 10 ms. A station that is not joined asks for one at every turn, before the frames, as before. The handshake is the radio's own part, so no frame depends on an event that came before it.
2. **The frame ring of `net.wit` 1.2 served over a FullMAC radio,** the interface unchanged. A SoftMAC radio keeps the calls.
   - Every length and index is read once from the shared memory and used from the copy; a slot without a length, too long, or asking for a checksum is dropped and counted.
   - A turn takes 8 frames at most from the ring, so that the radio's events, the key store and the other clients have their turn.
   - The radio's busy answer leaves the rest in the ring. A frame held before goes first.
   - Without a link, and when a new link comes up, the frames in the ring are dropped: they were meant for the network before.
   - A ring whose lender ended, or that had no `kick` for a second, is not used.

## On the A733

Orange Pi 4 Pro, AIC8800D80, channel 44 at 80 MHz, 2026-12-31. Both images have step 1, 205-NET-0146 and a stack that begins no call with less than 20 ms of its time left; RI23's `wlan` also serves the ring. Transfers of 4 MiB, KiB/s. The stack's send buffer followed the server's port (205-NET-0150).

| | RI22: calls | RI23: the ring |
|---|---|---|
| Down, all runs | 499–983, median 822 (15) | 3060–3355, median 3270 (13) |
| Up, 8 KiB send buffer (as on `main`) | 273, 279, 301 | 679, 864, 876 |
| Up, 32 KiB with Reno | 425, 434, 438 | 1761, 1887 |
| Up, 64 KiB with Reno | 455, 475, 484 | 2087, 2182, 2276 |
| Up, 64 KiB without a control | 450, 464, 486 | 2238, 2246, 2253 |
| Pings of 1400 bytes, the quickest of 50 / the mean | 4.1 / 7.6 ms | 3.4 / 4.7 ms |
| The stack passed the card over in a minute of `netbench` | 145208–154638 times | 0 |

The logs are `RI22-36.txt` (SHA-256 1dbc9a1291eed993…) and `RI23-40.txt` (8968a0b4d2dc4945…).

**At 2.4 GHz** (channel 8 at 20 MHz, the same evening; KiB/s): with the calls (RI22) 283–517 down, median 376 (9 runs), 89 and 107 up from 8 KiB, 98 to 245 from the larger buffers. With the ring 190–918 down, median 618 (9), 289 and 313 up from 8 KiB, 350 to 605 from the larger ones. The second is RI26, which has a kernel with cheaper calls as well (000-KRN-0490 and 0491), so the gain is not the ring's alone. With that kernel the ring carried 3323–4329 down at 5 GHz, median 4161 (15).

**What this does not show.** One evening, one place, one board. **The server was a computer that is on Wi-Fi itself,** so what is measured is the whole path, its second way through the air included. Its server ran in WSL, and WSL lost its network for some seconds 25 times within an hour that evening ([knowledge/73](../knowledge/75-measuring-a-network-whose-server-is-on-wifi.md)); RI22's first download of 499 may be one of these.

## Acceptance criteria

- [x] Host tests: when the radio is asked for frames and for events (`tests/network_budget_host.rs`); the ring's bounds with a client that writes nonsense, the order, the turn's limit, a link lost and a new one (`tests/wlan_fullmac_host.rs`).
- [x] QEMU x86-64, 4 CPUs: `net` (56 PASS; the download over SFTP skipped, no `sshd` on the host), `slowradio` (3 PASS), `svckill`, in a tree of this change with 205-NET-0146, 550-NET-0147, 0148, 500-ASR-0004's and a trial of 205-NET-0150 (2026-12-31).
- [x] The A733 at 5 GHz: `netbench` and the stack's counters with step 1 alone and with the ring (above).
- [x] The A733 at 2.4 GHz with the ring (above).
- [x] No event missed. On the A733 (RI26): joined at 5 GHz, left, joined at 2.4 GHz; the stack got its address back and kept its connection. A link lost: host tests. A radio's driver restarted under traffic (RI30, 2027-01-01, `aic8800` killed twice in the middle of a download): `wlan` withdrew the link, set the country again and joined the network of this boot by itself. The stack had its address on that card again 6.8 and 6.6 s after the kill, and the ring carried on. Both downloads of 16 MiB ended whole; the server sent again 12.8 and 12.0 s after its last byte.

`wlan` itself killed in the same run: the stack attached its ring to the new one within 10 ms, but the radio's driver refused the new station its limits and its join, as it was still joined for the old one. That is the driver's, in `main` too, and is mended in 205-DRV-0200.

## Related

[205-NET-0146](205-NET-0146-the-loop-woken-by-its-cards.md), 205-NET-0150 (the send buffer, the limit of uploads), 205-DRV-0197 and 205-DRV-0198 (the radio's receive side).
