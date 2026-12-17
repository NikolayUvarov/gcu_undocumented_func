# 800-LNK-0061 — The link negotiates its frames: a preamble byte, waits from the rate, frames up to 8 KiB (protocol 3)

**Type:** protocol, tool · **Owner:** `LNK` · **Priority:** P1 · **Status:** in progress (2026-12-17) · **Blocked by:** — · **Main task:** [800](800-mind-link.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3, MC-12.4, MC-12.7

**Asked by:** the maintainer, 2026-12-17, on [800-LNK-0060](../issues-done/800-LNK-0060-effector485-speed-and-frame-size.done)'s proposals: «да, делай как предложено A и B. Я бы еще и C сделал при передаче файлов - при помощи команд. А мы можем сделать поддержку версий протоколов, чтобы обе стороны согласовывали при передаче?»

## Problem

800-LNK-0060 measured the effector485 cable (two CH340 USB–RS-485 converters, LEG9's COM17 and the Orange Pi 4 Pro's `/dev/ttyUSB0`) and found:
- **A frame's first byte is lost above 460 800 bit/s.** The converters damage the first byte after an idle line, and that byte is the frame's leading zero. So the stock protocol got no answer at 921 600, 1 500 000 and 2 000 000 bit/s, and today's software runs only at 460 800 (37 KB/s).
- **A bench-only 0xFF before each frame** carried frames at every rate: 61 KB/s at 921 600, and 80 KB/s at 1 500 000 bit/s with a 30 ms first try.
- **A lost frame costs the default first try,** 220–290 ms, about 18 exchanges at 1 500 000 bit/s.
- **Each exchange costs about 4.3 ms beyond its bytes,** so 1 KiB frames pay it often: 25 % of an exchange at 921 600, 34 % at 1 500 000.

The maintainer's decision of 2026-12-17 (above):
- **A.** A preamble byte, 0xFF, before each frame, in every sender.
- **B.** A first try sized to the rate, `--timeout` kept as the override.
- **C.** Larger frames for file transfers, chosen per transfer by the command, up to a maximum both ends agree on.
- **Versions negotiated:** both ends agree, when they first talk, on the protocol version, the largest frame, the preamble and room for a window of frames in flight (0060's proposal D, not built now). Each uses the least both support.

## The compatibility exception (the maintainer's decision of 2026-12-17)

AGENTS.md, section 3, step 3: before the first release, no code keeps an older version of our own software, format or interface working. Here the maintainer asked for the versions to be negotiated: «А мы можем сделать поддержку версий протоколов, чтобы обе стороны согласовывали при передаче?»
- **Why it is needed:** the cable is the way back into machines that update at different times (the H5, the Zero 3, the MacBook Pro, the DEXP, the A733). A new `effector485` or `mindlink` that could not speak to a `link` not yet updated would lose that way back, which is a failure.
- **What is kept:** a new master or slave speaks protocol 1 to an end that does not negotiate. It then uses 1 KiB frames, today's waits at that line's rate, and after the hello no preamble.
- **The transition is explicit (MC-12.4):** the hello's version field says 3, an end of protocol 1 answers 1, and the new end then falls back.
- **When it goes:** each place of the fallback carries a one-line comment saying it goes once every machine runs a `link` of protocol 3.

## Plan

1. **`linkproto`:**
   - **Protocol 3:** the HELLO's version says 3; an end of 3 answers 3, or 1 to a master of 1. Then NEGOTIATE (channel 0, kind 4): version, flags (bit 0: the preamble), the largest payload, the window. Each end takes the least of both.
   - **A, the preamble:** 0xFF before a frame's leading zero.
     - The master sends it on its hello always (it does not know the other end yet), and after it only when both agreed.
     - A slave sends it only to a master of protocol 3 that agreed.
     - A receiver drops a run of one byte between zeros without counting it as a damaged frame: the preamble, whole or damaged.
   - **B, the waits:**
     - The first try is two exchanges of the largest agreed frame at the rate, with a margin.
     - The tries are as many as ride out 20 s of silence (800-LNK-0033), and at least 8.
     - Each try waits twice the one before, up to 4 s.
   - **C, frames up to 8 KiB:** `MAX_PAYLOAD` 8192. A put or get starts at the agreed largest chunk, halves it after an exchange sent again, and doubles it back after a run of clean ones (never below 1 KiB). Other answers fill up to the agreed largest.
2. **`link` (MIND Core):** its `Slave` in a static, since its buffers grow 8 times; the negotiation logged.
3. **`mindlink`, `effector485`:**
   - the waits from the rate after negotiation;
   - `--payload` up to 8192;
   - `mindlink hello` and effector485's hello say what was agreed;
   - effector485's bytes outside frames take no preamble for console text.
4. **Host tests:**
   - frames with the preamble;
   - a receiver fed stray and damaged first bytes;
   - the unchanged decoder of protocol 1 given the new frames;
   - negotiation new↔new and new↔old both ways;
   - the waits per rate;
   - large frames with damaged bytes.
5. **The QEMU suites** of the link (x86, aarch64).
6. **The bench, as 0060:** new↔new and new↔old at 460 800, 921 600, 1 500 000 and, if clean enough, 2 000 000 bit/s.
7. **Records:**
   - `docs/link/` (EN, RU) on protocol 3;
   - knowledge/20 updated with the new figures.

### QEMU gate (2026-12-17, LEG9, `ci_local` groups at 343fe60e2)

- x86: `link`, `linkupdate` (2 checks), `cable without words`, `refused cable` PASS. The build itself succeeded; the gate's clean-tree check after it failed because a text-only commit (ab4a37c71) moved HEAD while the build ran.
- aarch64: build clean; the same five checks PASS.
- Host tests (`scripts/host_tests.sh` through `ci_local`): PASS.

## Acceptance criteria

- [x] Protocol 3 in `linkproto`, `link`, `mindlink` and `effector485`, documented in `docs/link/protocol.md` and its Russian version.
- [x] Host tests pass: `linkproto`, `tools/mindlink` (the new ones among them).
- [x] The QEMU link suites pass on x86 and aarch64.
- [x] Bench: new↔new and new↔old put and get with equal hashes, per rate, with KB/s and the requests sent again.
- [x] knowledge/20 and the `docs/link` pages give the new figures and options.

## Progress (2026-12-17)

**Made** (343fe60e2; the plan above, in `linkproto`, `link`, `mindlink`, `effector485`), documented in `docs/link/protocol.md` sections 2, 3 and 3b and the other `docs/link` pages (EN, RU).

**What it does on the wire:**
- **The hello:** a master's HELLO says version 3 and goes with one 0xFF before its leading zero. A slave of protocol 3 answers 3, with the preamble.
- **NEGOTIATE (channel 0, kind 4):** both ends then exchange version, flags (bit 0, the preamble), their largest payload (8192) and window (1), and use the least of each.
- **After it:** each frame between them is `FF 00 <COBS> 00`, up to 8 KiB of payload. A put or get halves its chunk after an exchange sent again and doubles it back after 16 clean ones (never below 1 KiB). The master's first try is two exchanges of its current largest frame at the rate, plus 5 ms an exchange and 20 ms, with as many tries as ride out 20 s.
- **With an end of protocol 1:** its HELLO answer says 1, so the new end sends no NEGOTIATE and uses 1 KiB frames, protocol 1's waits (200 ms and four 1 KiB frames' time) and no preamble after the hello.
- **A receiver of protocol 3** drops a single byte between zeros (the preamble, whole or damaged) without counting it.

**Found while making it** (not in 0060's notes):
- **An unchanged receiver counts each preamble as a damaged frame.** It still finds every frame, as `the_decoder_of_protocol_1_takes_the_new_frames` shows. MIND Core's `link` logs its count whenever it changes (`[LINK] N DAMAGED FRAMES DROPPED SO FAR`). So the preamble goes to an end of protocol 1 only on the hello, the one frame sent before the other end is known: one such line per hello in an old `link`'s log.
- **A shared line** (several machines on one pair, 800-LNK-0026): a `link` of protocol 1 hears the preamble of every frame between a master and a slave of protocol 3 and counts each, so its log grows by a line per frame it hears, until it is updated. No shared line is known to be in use with mixed versions; a master can offer no preamble (`Client::preamble`), but no option sets it yet.
- **effector485's bytes outside frames** would have shown each preamble in the console's view. It now drops a single byte before a zero and a 0xFF that ends a run, and takes a frame whose leading zero came damaged after its preamble as no printing.
- **`link`'s buffers grow 8 times** (about 45 KiB): its `Slave` moved to a static that is all zeros, so it is in `.bss` and costs no bytes in `link.elf`.

**Host tests** (`cargo test`, 2026-12-17, LEG9's WSL):
- `linkproto`: 32 passed, 6 of them new:
  - `frames_with_the_preamble`;
  - `a_line_that_damages_the_first_byte`;
  - `the_decoder_of_protocol_1_takes_the_new_frames`;
  - `negotiation_new_and_old_both_ways`;
  - `waits_follow_the_rate`;
  - `large_frames_over_a_damaging_line`.
- `tools/mindlink`: 40 passed, among them the new `the_frames_agreed` (mindlink against `serve`, 8 KiB both ways, the waits per rate) and effector485's `preambles_are_not_shown`.

**The bench, 2026-12-16 22:23–22:45 UTC (01:23–01:45 on 2026-12-17 at LEG9),** as 0060's:
- **The configuration:**
  - the effector485 cable, two WCH CH340 USB–RS-485 converters; LEG9's COM17 (Windows' driver) and the Orange Pi 4 Pro's `/dev/ttyUSB0` (Ubuntu, `ch341`);
  - `mindlink serve --turnaround 0` on the board, files in tmpfs; `mindlink.exe` on LEG9 with its defaults;
  - "new" is 343fe60e2; "old" is `main` c2750834c (protocol 1); each built for Windows and for static aarch64 Linux;
  - 1 MiB and 4 MiB random files, SHA-256 compared on both ends;
  - the board ran another project's video programs throughout (load average about 5.5);
  - held under the board lock. The maintainer's daemon was stopped for it and started again with its own command.
- **The logs:** LEG9's `~/.local/share/mind-bench/lnk-speed/lnk0061/`. knowledge/20 has the tables and reasoning.

| Board | LEG9 | Rate (bit/s) | Agreed | File × runs | Put KB/s (sent again) | Get KB/s (sent again) |
|---|---|---|---|---|---|---|
| old | old | 460 800 | protocol 1 | 1 MiB × 1 | 37.8 (0) | 37.7 (0) |
| old | new | 460 800 | protocol 1 (fallback) | 1 MiB × 1 | 37.8 (0) | 37.6 (0) |
| new | old | 460 800 | protocol 1 (fallback) | 1 MiB × 1 | 37.8 (0) | 37.6 (0) |
| new | new | 460 800 | 3, 8 KiB, preamble | 4 MiB × 1 | 44.7 (0) | 44.6 (0) |
| new | new | 921 600 | 3, 8 KiB, preamble | 4 MiB × 3 | 73.9 (11), 76.1 (7), 75.0 (9) | 79.6 (0), 77.0 (6), 77.6 (5) |
| new | new | 921 600 | 3, 1 KiB (`--payload 1024`) | 1 MiB × 1 | 60.8 (3) | 60.8 (1) |
| new | new | 1 500 000 | 3, 8 KiB, preamble | 4 MiB × 3 | 81.0 (80), 79.2 (95), 79.1 (97) | 86.4 (65), 86.6 (69), 90.1 (58) |
| new | new | 1 500 000 | 3, 1 KiB (`--payload 1024`) | 1 MiB × 1 | 76.3 (16) | 76.4 (14) |
| new | new | 2 000 000 | 3, 8 KiB, preamble | 1 MiB × 1 | 22.9 (363) | 36.4 (259) |

Every hash was equal.
- **The speedup** against the same session's 37.8 KB/s: 2.0–2.1 × at 921 600 bit/s, 2.1 × (put) and 2.3–2.4 × (get) at 1 500 000.
- **At 921 600 bit/s:** a new master's hello to an old server was answered at its second try; an old master got no answer from a new server (8 tries, 20 s).
- **effector485 of protocol 3** (`daemon COM17` on another port, 1 MiB, hashes equal):
  - to a new server at 921 600: put in 15.9 s, get in 12.9 s, named `…, protocol 3, payload up to 8192, preamble`;
  - to an old server at 460 800: put in 28.4 s, get in 28.5 s, named `…, protocol 1`.

**The new builds on LEG9,** beside the daemon's, from 343fe60e2:
- `C:\common_virtual\Culture\mindlink\effector485-lnk0061.exe` (SHA-256 `e6b67b68…`);
- `C:\common_virtual\Culture\mindlink\mindlink-lnk0061.exe` (`5979dfca…`).

The daemon in use, `effector485.exe` (`45108a5d…`), was not replaced. It runs again since 2026-12-16 22:45 UTC, with its output in `effector485-a733-lnk0061-20261217-014500.*.log`, and answers on 127.0.0.1:8485 with its 12 queued operations.

**To switch the daemon to protocol 3:**
1. Stop `effector485.exe`.
2. Start `effector485-lnk0061.exe daemon COM17 --baud 460800 --listen 127.0.0.1:8485` in its place. Its state (the queue and the results in `.effector485`) is read as before.
3. It speaks protocol 1 to a machine whose `link` is not updated yet, and protocol 3 to one that is.
4. A higher rate needs both ends changed: `baud=` in the machine's `link.conf` and the daemon's `--baud`.

## Related

[800](800-mind-link.md), [800-LNK-0060](../issues-done/800-LNK-0060-effector485-speed-and-frame-size.done), [800-LNK-0033](800-LNK-0033-a-machine-busy-writing-its-disk-ends-no-put.md), [800-LNK-0026](800-LNK-0026-several-machines-on-one-line.md), [800-LNK-0039](800-LNK-0039-effector485-as-the-effector-agents-engine.md), [docs/link/protocol.md](../docs/link/protocol.md), [knowledge/20](../knowledge/20-effector485-line-speed.md).
