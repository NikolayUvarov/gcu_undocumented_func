# The effector485 cable's speed: two CH340 RS-485 converters, the raw line and MIND Link

**Status:** measured on 2026-12-16 19:52–20:57 UTC, with today's protocol and a bench-only variant ([800-LNK-0060](../issues-done/800-LNK-0060-effector485-speed-and-frame-size.done)). Measured again on 2026-12-16 22:23–22:45 UTC (01:23–01:45 on 2026-12-17 at LEG9) with protocol 3, which made proposals A, B and C ([800-LNK-0061](../issues/800-LNK-0061-the-link-negotiates-its-frames.md), [the protocol 3 section](#protocol-3-800-lnk-0061-measured-2026-12-16)). Both runs used one cable and one pair of converters, and every figure below holds for that configuration only (MC-12.1). Test results are evidence, not proofs (MC-12.2). Proposal D is a plan, not a fact (MC-12.3).

## Short answer

**With protocol 3 (800-LNK-0061),** on the same cable, 2026-12-16 22:23–22:45 UTC:
- **921 600 bit/s:** 74–76 KB/s put and 77–80 KB/s get, 3 × 4 MiB each way, all hashes equal. That is 2.0–2.1 × today's 37.8 KB/s at 460 800, measured in the same session.
- **1 500 000 bit/s:** 79–81 KB/s put and 86–90 KB/s get, 3 × 4 MiB each way, all hashes equal, with 58–97 requests sent again a transfer. That is 2.1 × (put) and 2.3–2.4 × (get).
- **460 800 bit/s,** 8 KiB frames: 44.7 KB/s, 1.18 × the 1 KiB frames.
- **An end of protocol 1** with an end of protocol 3 at 460 800 bit/s: 37.6–37.8 KB/s each way, as two ends of protocol 1, with nothing sent again.
- **2 000 000 bit/s** still loses many frames: 23 and 36 KB/s for 1 MiB, but the transfers end with equal hashes.
- **The settings:** no option; the rate alone (`--baud`, and `baud=` in a MIND Core machine's `link.conf`). Both ends negotiate the 0xFF preamble and 8 KiB frames, and the first try's wait follows the rate.
- **Which rate:** 921 600 sent 0–11 requests again a transfer; 1 500 000 was 5–15 % faster and sent 58–97 again.

**Before it** (800-LNK-0060, 2026-12-16):

- **Today's software runs only at 460 800 bit/s on this pair:** 37.0 KB/s put and 36.8 KB/s get with 1 KiB frames, 80 % of the raw line (46.0 KB/s).
- **Above 460 800 the stock protocol gets no answer at all,** at 921 600, 1 500 000 and 2 000 000 bit/s. The first byte after the line was idle arrives damaged, and that byte is the frame's leading zero. 800-LNK-0004 saw the same on another CH340 pair on 2026-10-20.
- **One 0xFF byte before each frame** (a bench-only build, not in the repository) makes every rate carry frames.
  - **At 921 600 bit/s** with 1 KiB frames and no server pause: 60.1–61.5 KB/s in 3 × 4 MiB each way, with every hash equal and 0.2 % of exchanges repeated. That is 1.65 × today's speed.
  - **The fastest reliable setting found:** 1 500 000 bit/s with a 30 ms first try. It gave 78.6–80.6 KB/s in 3 × 4 MiB each way, with every hash equal and about 1 % of exchanges repeated. That is 2.15 × today's speed.
  - **2 000 000 bit/s** was slower than both, because of lost bytes.
- **The converters limit the line:** each CH340 leaves the line idle between its 32-byte USB packets above 460 800 bit/s, so it delivers 90.7 % of 921 600, 82.8 % of 1 500 000 and 76.3 % of 2 000 000 bit/s. They damage bytes from 921 600 up, and at 2 000 000 they lose about 1 byte in 4 000.
- **The protocol limits the rest:** each request waits for its answer, and an exchange costs about 4.3 ms beyond its bytes' time on the line. At 921 600 bit/s that is a quarter of each 1 KiB exchange, and its share grows with the rate.

## The setup

| Item | Value |
|---|---|
| LEG9's end | WCH CH340 USB–RS-485 converter, `USB\VID_1A86&PID_7523`, Windows' `COM17`, Windows' CH340 driver |
| The far end | a second CH340 USB–RS-485 converter (1A86:7523) on the Orange Pi 4 Pro (A733) under Ubuntu 1.0.6 (Linux 5.15.147-sun60iw2), `/dev/ttyUSB0`, the `ch341` driver |
| Between them | the effector485 cable as the maintainer left it after swapping the two converters on 2026-12-16 at about 19:45 UTC. Its length, termination and the converters' transceiver chips were not seen and are not known |
| Direction control | automatic in the converters: neither program drives RTS or DE for each frame |
| Frames | 8N1, so 10 bits a byte; "% of the line" below reckons with the nominal rate |
| Rates the chips make | Linux's `ch341` divides 48 MHz, so 460 800 becomes 461 538 and 921 600 becomes 923 077; 1 500 000 and 2 000 000 are exact. Windows' driver was not asked |

## Method

- **The raw line:** `rawline` (a bench tool written for this, Rust, standard library only) opens the port raw at the rate. `send` writes a 2 MiB random block in one call and waits for the line to drain. `recv` reads until 2 MiB came or the line was quiet for 2 s, and times its first byte to its last. One side sends at a time.
- **The comparison** walks the sent and received blocks together and classifies each fault: a substituted byte, a lost byte, an extra byte, or a burst (the receiver lost the characters' framing and gave garbage until it found a start bit again), with the offset of each.
- **The protocol:** `mindlink` built from `main` 3c557d409: statically linked for aarch64 on the board (`mindlink --baud B --turnaround T /dev/ttyUSB0 serve /tmp/lnk/srv`, files in tmpfs), and `mindlink.exe` for Windows on LEG9 (`--baud B --payload P COM17 put|get`). A put used `--force`, so no stat came first. Each transfer's SHA-256 was compared on both ends, beyond the protocol's own check. The rate is mindlink's own figure: the transfer from its open to its close, the hello excluded.
- **The bench-only variant** adds one 0xFF byte before each frame's leading zero, on both ends (`MINDLINK_PREAMBLE=1`). It is not in the repository. A receiver without it takes the lone 0xFF as a damaged frame and drops it, so the change keeps the wire compatible.

## The raw line

2 MiB (2 097 152 bytes) of random data a run. "b→L" is the board's converter sending and LEG9's receiving; "L→b" the reverse. "Bad bytes" counts substituted and lost bytes and the sent bytes inside bursts.

| Rate (bit/s) | Runs each way | Throughput (both ways) | % of the line | b→L bad bytes per run | L→b bad bytes per run |
|---|---|---|---|---|---|
| 460 800 | 2 | 46.0 KB/s | 99.8 | 0, 0 | 0, 0 |
| 921 600 | 3 | 83.6 KB/s | 90.7 | 24, 3, 7 | 1, 16, 14 |
| 1 500 000 | 3 | 124.2 KB/s | 82.8 | 10, 17, 16 | 120, 245, 133 |
| 2 000 000 | 3 | 152.7 KB/s | 76.3 | 422, 508, 536 | 946, 1 395, 1 562 |

3 000 000 bit/s was not tried, because 2 000 000 was not clean.

**What the raw runs show:**
- **The sending CH340 does not keep the line busy above 460 800 bit/s.** Both senders, the board's (Linux) and LEG9's (Windows), gave the same rate to 0.1 % at each rate. The shortfall comes to an idle gap of about 36 µs per 32 bytes at 921 600, 44 µs at 1 500 000 and 50 µs at 2 000 000 bit/s. 32 bytes is the CH340's USB packet, so the chip seems to wait for its next packet with its transmitter idle. That is an inference from the rates and the offsets below, not seen on a scope.
- **The first byte after the line was idle arrived damaged** in all 18 runs at 921 600 and above, both ways, and in none of the 4 at 460 800. It arrived shifted by about one bit (0x0C as 0x86 and 0x8E).
- **The other damage in the board's stream sat at 32-byte boundaries:** every fault in b→L at 921 600 and 1 500 000 whose offset was recorded was at an offset divisible by 32. That is all of them in the third runs (3 of 3 and 12 of 12) and the first eight of each earlier run. So the damage follows the sender's idle gaps. This is consistent with the converters' automatic direction control turning the driver off during a gap and on again too late for the next start bit. The converters' circuit has not been seen.
- **At 1 500 000 L→b and at 2 000 000 both ways, whole bytes went missing at any offset,** not at packet boundaries: 397 to 520 lost bytes per 2 MiB at 2 000 000. That is the receiving side: the converter's buffer overrun, or the transceivers and cable at that rate. These runs do not tell the two apart.

## MIND Link, stock (`main` 3c557d409)

| Rate | Payload | Server pause | File | Put | Get | Requests sent again |
|---|---|---|---|---|---|---|
| 460 800 | 1024 | 500 µs | 4 MiB | 37.0 KB/s (113.3 s) | 36.8 KB/s (114.0 s) | 0, 0 |
| 921 600 | 1024 | 500 µs | 1 MiB | no answer | — | — |
| 1 500 000 | 1024 | 500 µs | 1 MiB | no answer | — | — |
| 2 000 000 | 1024 | 500 µs | 1 MiB | no answer | — | — |

**Why there was no answer.** `mindlink sniff` on the board at 921 600, while LEG9 sent a hello, showed the first try's frame intact and the second try's leading zero arriving as 0x80, the rest of the frame intact. A frame begins with a zero that ends whatever came before it (800-LNK-0039). When that zero arrives as another byte, the receiver joins it to the frame, the CRC fails, and the frame is dropped. In the raw runs the board's first byte was damaged every time (9 of 9 at these rates), so its answers could not pass even when a request did. The answers themselves were not sniffed.

## MIND Link with one preamble byte (bench-only variant)

**The sweep:** 1 MiB (1 048 576 bytes) a run, one run per cell, every hash equal. "Sent again" is mindlink's count of requests repeated after a lost request or answer. "First try" is how long the master waits for an answer before sending the request again: the default is 200 ms plus four largest frames' time, 220 to 245 ms at these rates.

| Rate (bit/s) | Server pause | Payload | First try | Put KB/s (sent again) | Get KB/s (sent again) |
|---|---|---|---|---|---|
| 921 600 | 500 µs | 1024 | default | 59.3 (0) | 58.1 (1) |
| 921 600 | 500 µs | 512 | default | 46.2 (0) | 45.7 (0) |
| 921 600 | 500 µs | 256 | default | 31.6 (0) | 30.8 (2) |
| 921 600 | 100 µs | 1024 | default | 59.2 (2) | 60.4 (0) |
| 921 600 | 100 µs | 512 | default | 47.5 (1) | 46.4 (2) |
| 921 600 | 100 µs | 256 | default | 31.9 (1) | 33.0 (0) |
| 921 600 | 0 µs | 1024 | default | 61.6 (0) | 61.2 (0) |
| 921 600 | 0 µs | 512 | default | 48.4 (1) | 48.2 (0) |
| 921 600 | 0 µs | 256 | default | 31.3 (1) | 33.7 (0) |
| 1 500 000 | 500 µs | 1024 | default | 60.8 (16) | 70.5 (6) |
| 1 500 000 | 500 µs | 512 | default | 52.7 (7) | 50.7 (9) |
| 1 500 000 | 500 µs | 256 | default | 35.3 (6) | 34.1 (8) |
| 1 500 000 | 100 µs | 1024 | default | 71.8 (7) | 70.3 (8) |
| 1 500 000 | 100 µs | 512 | default | 57.9 (3) | 53.7 (8) |
| 1 500 000 | 100 µs | 256 | default | 36.5 (9) | 36.0 (9) |
| 1 500 000 | 0 µs | 1024 | default | 67.2 (12) | 69.9 (9) |
| 1 500 000 | 0 µs | 512 | default | 54.0 (10) | 57.5 (4) |
| 1 500 000 | 0 µs | 256 | default | 36.9 (11) | 37.2 (8) |
| 2 000 000 | 500 µs | 1024 | default | 11.0 (300) | 10.5 (288) |
| 2 000 000 | 500 µs | 512 | default | 12.7 (264) | 12.8 (251) |
| 2 000 000 | 500 µs | 256 | default | 12.0 (247) | 11.6 (255) |

The 2 000 000 bit/s runs with a 100 and 0 µs pause were not made: at 500 µs the payloads repeated 29 % (1024), 13 % (512) and 6 % (256) of their exchanges, and the pause had made no clear difference at the other rates.

**A shorter first try.** When a frame is lost, the master waits out the whole first try before sending it again, so at 1 500 000 bit/s the retries cost about 3 s of 15. `mindlink --timeout <ms>` shortens the first try; each later try still doubles, up to 4 s:

| Rate (bit/s) | Server pause | Payload | First try | Put KB/s (sent again) | Get KB/s (sent again) |
|---|---|---|---|---|---|
| 921 600 | 0 µs | 1024 | 35 ms | 61.6 (0) | 61.2 (0) |
| 1 500 000 | 0 µs | 1024 | 30 ms | 79.7 (10) | 80.0 (7) |
| 2 000 000 | 0 µs | 1024 | 25 ms | 40.5 (295) | 47.6 (260) |

## The reliability runs

"Reliable" here means that three 4 MiB (4 194 304 byte) transfers each way all completed, with the SHA-256 equal on both ends. Requests sent again are counted, not excluded. A 4 MiB transfer is about 4 130 exchanges.

| Setting (all with 1 KiB frames and no server pause) | Put KB/s (sent again) | Get KB/s (sent again) |
|---|---|---|
| 921 600, preamble, default first try (245 ms) | 60.1 (7), 61.5 (1), 61.0 (3) | 60.7 (2), 61.1 (0), 60.9 (1) |
| 1 500 000, preamble, first try 30 ms | 78.9 (49), 78.6 (55), 79.5 (41) | 80.1 (23), 80.6 (15), 79.8 (27) |
| 460 800, stock (1 MiB, one run each way) | 37.9 (0) | 37.7 (0) |

Without the pause, stock 460 800 gained 2 % over the default 500 µs (37.9 and 37.7 against 37.0 and 36.8 KB/s). MIND Core's `link` already answers without one.

## Where the time goes

**Fitted from the sweep.** A file of n exchanges took n × (a fixed part + its bytes' time). A least-squares fit over the six 921 600 bit/s runs at each pause (no run with more than 2 requests sent again):

| Server pause | Fixed part of an exchange | Per byte on the wire |
|---|---|---|
| 0 µs | 4.2 ms | 11.6 µs |
| 100 µs | 4.1 ms | 12.1 µs |
| 500 µs | 4.4 ms | 12.2 µs |

The per-byte part is the CH340's own pace at 921 600 (11.96 µs a byte in the raw runs, against 10.85 µs at the nominal rate). The stock runs at 460 800 give the same fixed part: a 1 KiB put exchange took 27.4 ms, of which its 1 058 bytes need 22.9 ms on the line, leaving 4.5 ms (get: 4.6 ms).

So **each request and answer costs about 4.3 ms besides its bytes,** at 460 800 and 921 600 alike. At 1 500 000, where retries blur the fit, it gave 3.5–3.9 ms. The 4.3 ms was not broken down further. It lies somewhere in both converters' USB paths, both hosts' drivers and the two programs' turns. The server's pause before answering (`--turnaround`, 500 µs by default; MIND Core's `link` has none) is at most about 0.5 ms of it.

**Its share with 1 KiB frames** (1 016 data bytes and about 1 060 bytes on the wire an exchange; the bytes' time at the CH340's measured pace):

| Rate (bit/s) | Bytes' time | Exchange | Share of the 4.3 ms | Ceiling without losses |
|---|---|---|---|---|
| 460 800 | 22.9 ms | 27.2 ms | 16 % | 37 KB/s (measured 37.0) |
| 921 600 | 12.7 ms | 17.0 ms | 25 % | 60 KB/s (measured 61.6) |
| 1 500 000 | 8.5 ms | 12.8 ms | 34 % | 79 KB/s (measured 80.0 with a 30 ms first try) |
| 2 000 000 | 6.9 ms | 11.2 ms | 38 % | 91 KB/s (measured 47.6: losses) |

## Protocol 3 (800-LNK-0061), measured 2026-12-16

**What changed in the software:**
- **A:** the 0xFF preamble before each frame, negotiated;
- **B:** the first try sized to the rate, two exchanges of the largest frame agreed and a margin. 256 ms at 921 600 and 169 ms at 1 500 000 with 8 KiB frames; a put or get resizes it with its frames;
- **C:** frames up to 8 KiB. A put or get halves its frames after an exchange sent again and doubles them back after 16 clean ones (docs/link/protocol.md, section 3b).

**The setup:**
- **The cable and converters,** the drivers and the programs' roles: as 2026-12-16 above.
- **The builds:**
  - "new" is `mindlink` from branch `claude/800-LNK-0061-link-negotiates-frames` at 343fe60e2;
  - "old" is `main` c2750834c, protocol 1;
  - each built for `x86_64-pc-windows-gnu` and for `aarch64-unknown-linux-gnu` (static).
- **The server:** `mindlink serve` on the board at `--turnaround 0`, as MIND Core's `link`; files in tmpfs.
- **The master:** its defaults (no `--timeout`, `--tries` or `--payload`) unless a row names one.
- **The files:** 1 MiB and 4 MiB of random data, SHA-256 `e367a8b6…` and `371b6a35…`, compared on both ends after each transfer.
- **Different from 2026-12-16:**
  - the board ran another project's video and text-animation programs all along, a load average of 5.3–5.6 on its 8 cores. Nothing of ours ran there besides the server;
  - LEG9's load average was 1.2–2.0.

**The baseline and an end of protocol 1** (460 800 bit/s, 1 MiB, one run each way):

| Board's server | LEG9's master | Hello | Put KB/s (sent again) | Get KB/s (sent again) |
|---|---|---|---|---|
| old | old | protocol 1, 290 ms a try, 8 tries | 37.8 (0) | 37.7 (0) |
| old | new | protocol 1: the new master falls back, 290 ms, 8 tries | 37.8 (0) | 37.6 (0) |
| new | old | protocol 1: the new server answers as before | 37.8 (0) | 37.6 (0) |

At 921 600 bit/s, a new master's hello to an old server was answered at its second try. Its preamble brought the request across, and one of the server's answers, sent without a preamble, came through. Nothing more was tried there. An old master got no answer from a new server in 8 tries (20 s): its frames carry no preamble, as on 2026-12-16.

**New and new** (all hashes equal):

| Rate (bit/s) | Agreed | First try | File × runs | Put KB/s (sent again) | Get KB/s (sent again) |
|---|---|---|---|---|---|
| 460 800 | 8 KiB, preamble | 482 ms, 8 tries | 4 MiB × 1 | 44.7 (0) | 44.6 (0) |
| 921 600 | 8 KiB, preamble | 256 ms, 9 tries | 4 MiB × 3 | 73.9 (11), 76.1 (7), 75.0 (9) | 79.6 (0), 77.0 (6), 77.6 (5) |
| 921 600 | 1 KiB (`--payload 1024`), preamble | 61 ms, 11 tries | 1 MiB × 1 | 60.8 (3) | 60.8 (1) |
| 1 500 000 | 8 KiB, preamble | 169 ms, 9 tries | 4 MiB × 3 | 81.0 (80), 79.2 (95), 79.1 (97) | 86.4 (65), 86.6 (69), 90.1 (58) |
| 1 500 000 | 1 KiB (`--payload 1024`), preamble | 49 ms, 11 tries | 1 MiB × 1 | 76.3 (16) | 76.4 (14) |
| 2 000 000 | 8 KiB, preamble | 135 ms, 9 tries | 1 MiB × 1 | 22.9 (363) | 36.4 (259) |

**effector485 of protocol 3** (`daemon COM17` on another port, 1 MiB each way, the operation's time from submit to completed):

| Board's server | Rate (bit/s) | Endpoint's name | Put | Get |
|---|---|---|---|---|
| new | 921 600 | `mindlink serve on orangepi4pro, protocol 3, payload up to 8192, preamble` | 15.9 s, 66 KB/s, hash equal | 12.9 s, 81 KB/s, hash equal |
| old | 460 800 | `mindlink serve on orangepi4pro, protocol 1` | 28.4 s, 37 KB/s, hash equal | 28.5 s, 37 KB/s, hash equal |

**What these runs show:**
- **A works without a bench build or an option:** every rate from 921 600 up carried frames with the defaults.
- **B:** with 1 KiB frames and the default first try (49 ms), 1 500 000 gave 76.3 KB/s. On 2026-12-16 the old default (228 ms) gave 61–72 KB/s, and a hand-set 30 ms first try 79–80.
- **C:**
  - 8 KiB frames gave 1.18 × at 460 800, 1.22–1.31 × at 921 600 (against 60.8 KB/s with 1 KiB in the same session), and 1.04–1.18 × at 1 500 000;
  - the fixed 4.3 ms per exchange is paid an eighth as often;
  - at 921 600 the fit above predicts 79 KB/s for 8 KiB frames without losses (4.3 ms + 8 257 bytes × 11.96 µs per 8 184 bytes); 74–80 were measured.
- **Put is slower than get at 1 500 000, and sends more again.** A put's large frames go from LEG9 to the board, the direction that lost 120–245 bytes per 2 MiB in the raw runs. A get's go the other way, which lost 10–17. Each frame lost makes the put's frames smaller for a while.
- **The fallback costs nothing measurable:** an end of protocol 1 with a new one moved 1 MiB at the same 37.6–37.8 KB/s as two old ends.
- **2 000 000 bit/s is still the slowest rate above 460 800,** but it no longer fails: the frames shrink and the tries ride out the losses.
- **Not measured:**
  - MIND Core's `link`. Its storage may answer more slowly than the board's tmpfs, which would show as exchanges sent again;
  - the converters' own share of the per-exchange time with 8 KiB frames.

## What limits the speed, and what would help

### On these converters

1. **The line.** 46.0 KB/s at 460 800 bit/s is all the line carries. Above it the CH340 pair sends at most 83.6, 124.2 and 152.7 KB/s at 921 600, 1 500 000 and 2 000 000 bit/s, because of the idle gaps between its 32-byte packets.
2. **Damage.** The line was clean at 460 800 in these runs. From 921 600 up, the first byte after the line was idle and bytes after the sender's gaps arrive damaged. At 2 000 000 the receivers lose about 1 byte in 4 000, which loses a quarter of the 1 KiB exchanges.
3. **The best of them with 1 KiB frames and the preamble** is 1 500 000 bit/s with a 30 ms first try: about 80 KB/s, with about 1 % of exchanges repeated. 921 600 bit/s is slower (61 KB/s) but repeated almost nothing.

### In the protocol (A, B and C made in protocol 3, 800-LNK-0061; D still a proposal)

- **A. A preamble byte. It is needed for anything above 460 800 bit/s on converters like these.** Made in protocol 3, negotiated with the other end; measured above.
  - **The change:** `linkproto`'s `frame::encode` sends one 0xFF before the frame's leading zero. A late driver turn-on can then damage only the 0xFF: its start bit is its only low bit, and the line is idle for eight bit times before the zero.
  - **Measured** with the bench variant above: every rate then carried frames.
  - **Compatibility:** the wire stays compatible. A receiver without the change takes the lone 0xFF as a damaged frame and drops it. To send it, an end needs the new `linkproto`: `mindlink`, `effector485` and MIND Core's `link` all use it.
  - **Cost:** one byte a frame (0.1 %).
  - **Caveat:** on a board's console UART shared with a terminal (800-LNK-0039), the 0xFF shows as a character. It could be limited to RS-485 lines, like `--turnaround`.
- **B. A first try sized to the rate.** Made in protocol 3, with as many tries as ride out 20 s of silence; measured above.
  - **Today:** the first try waits 200 ms plus four largest frames' time, so a lost frame costs about 230 ms. At 1 500 000 that is 18 exchanges' worth.
  - **Measured:** a first try of about twice an exchange's time (30 ms at 1 500 000) raised that rate from 61–72 KB/s (default first try, any pause) to 79–80 KB/s.
  - `--timeout` does this today in `mindlink` and `effector485`. A default derived from the rate would need no option.
- **C. Bigger frames.** Made in protocol 3: up to 8 KiB, chosen by each put and get, which shrinks them on a lossy line; measured above. Why 8 KiB: CRC-32C keeps the same guarantees from 1 KiB to well past 8 KiB (docs/link/protocol.md, section 3b), so the measured damage chose the limit. At 921 600 the fit predicts 81 KB/s for 16 KiB frames without losses, against 79 for 8 KiB: 3 % more, while a lost frame costs twice as much.
  - **The gain:** the 4.3 ms is paid once an exchange, so 4 KiB frames pay it a quarter as often. At 921 600 that would be about 4.3 ms + 4 132 × 11.96 µs = 53.7 ms per 4 088 bytes, 76 KB/s against 61 (an estimate, not measured).
  - **The cost:** `MAX_PAYLOAD` sizes fixed buffers on both ends, MIND Core's `link` too. On a lossy line a lost frame costs four times as much, so this helps on a clean line only.
  - **Compatibility:** the hello already agrees on the smaller of the two ends' payloads, so old and new ends still meet.
- **D. A window of unanswered frames.**
  - **The change:** the master sends several data frames (e.g. 8 × 1 KiB) and the slave answers once for all of them; a get asks for several chunks at once.
  - **The gain:** the 4.3 ms is paid once a window, and the throughput nears the line's. These are estimates, not measured: about 78 KB/s at 921 600 and 115 KB/s at 1 500 000 on these converters if the losses stay as measured, and up to about 190 KB/s at 2 000 000 on a converter that sends without gaps or losses.
  - **The cost:** it changes the protocol's rule that each request is answered before the next is sent (docs/link/protocol.md). It keeps RS-485's one sender at a time. It needs a new protocol version and an explicit transition (MC-12.4).

### What a faster converter must be (for the maintainer's search)

Each direction uses one converter's transmitter and the other's receiver, so both ends need the new converter.
- **A transmitter that keeps the line busy at the rate**, with no idle gaps between USB packets. These CH340s filled 99.8 % of 460 800 bit/s and 76 % of 2 000 000.
- **Direction control from the UART chip's own transmit-enable output** (FTDI's TXDEN, or a chip's RS-485 mode), not a circuit that guesses from the data. Then the first byte after idle is not damaged, and stock frames might pass above 460 800 without proposal A. That is untested: no such converter was at hand.
- **A transceiver rated well above the rate**, and a receiver that does not drop bytes at it. These lost about 1 byte in 4 000 at 2 000 000.
- **Low USB latency**, since every exchange pays it twice: FTDI's latency timer set to 1 ms (docs/link/mindlink.md).
- **Candidates by their makers' figures, not tested here:** FTDI FT232R (UART to 3 Mbaud, TXDEN output) and FT232H (USB high-speed, UART to 12 Mbaud, TXDEN output).
- **What it buys with today's stop and wait.** These are estimates for 1 KiB frames on a clean line, if the 4.3 ms per exchange stays: about 105 KB/s at 2 Mbit/s, 130 KB/s at 3 Mbit/s and 195 KB/s at 12 Mbit/s. These CH340s already give 80 KB/s at 1 500 000 with proposals A and B. A faster converter alone therefore gains about 1.3 to 2.4 times at most. The line's full rate needs proposal D (or C) as well.

## Negative results and open questions

- **The stock protocol above 460 800 bit/s** (protocol 1, still what an end not yet updated speaks): no answer at 921 600, 1 500 000 and 2 000 000. 800-LNK-0004 saw the same on another CH340 pair on 2026-10-20: damaged frames at 576 000, no answer at 921 600. That record took it for the line's limit. These runs show that the line carries data at those rates and that the frames' first byte is what fails.
- **2 000 000 bit/s is slower than 921 600 even with the preamble:**
  - 10.5–12.8 KB/s with the default first try and 40.5–47.6 KB/s with a 25 ms one;
  - smaller frames did not rescue it: 12.0 and 11.6 KB/s at 256 bytes, against 11.0 and 10.5 at 1024.
- **3 000 000 bit/s** was not tried.
- **The server's pause** (500, 100 or 0 µs) changed the throughput by less than the run-to-run spread at 921 600 (59.3–61.6 KB/s put).
- **Not separated:** whether the losses at 2 000 000 are the receiving CH340's buffer overruns, or the transceivers and cable. The converters' transceiver chips and the cable's length and termination are unknown.
- **Not measured:** MIND Core's own `link`. The board ran Ubuntu and `mindlink serve` here, and MIND Core's `usb_serial` path may differ.

## Sources

- **The runs' logs, tools and the bench variant's patch** (`raw.log`, `proto.log`, `rawline.rs`, `raw.sh`, `proto.sh`, `cmpb.py`, `preamble-bench-variant.diff`). They are on LEG9 in `~/.local/share/mind-bench/lnk-speed/`, not in the repository.
- **Protocol 3's runs** (`bench.log`, `bench.sh`, `proto.sh`, the test daemons' logs, the binaries' SHA-256): on LEG9 in `~/.local/share/mind-bench/lnk-speed/lnk0061/`.
- **The random blocks' SHA-256:**
  - the raw 2 MiB `7585c40366ce73dc…`;
  - the 4 MiB `88b0eba4c13e58f5…`;
  - the 1 MiB `18f727509ec036c2…`.
- **`mindlink` from `main` 3c557d409** (`tools/mindlink`, `linkproto`), built for `x86_64-pc-windows-gnu` and for `aarch64-unknown-linux-gnu` (static).
- **The code the reasoning rests on:**
  - `linkproto/src/frame.rs`: the leading zero and `MAX_WIRE`;
  - `linkproto/src/endpoint.rs`: stop and wait, and the first try's doubling up to 4 s;
  - `tools/mindlink/src/main.rs`: the default first try;
  - `link/src/main.rs`: MIND Core's `link` has no pause before answering.
- **The earlier records:**
  - [800-LNK-0004](../issues/800-LNK-0004-mindlink-the-host-tool.md), 2026-10-20;
  - [800-LNK-0002](../issues/800-LNK-0002-usb-serial-ftdi-and-ch340.md);
  - effector485's traffic lines in its December logs on LEG9 (`C:\common_virtual\Culture\mindlink\effector485-a733-*.err.log`).
