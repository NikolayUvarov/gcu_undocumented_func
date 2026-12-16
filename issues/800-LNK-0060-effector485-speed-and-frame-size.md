# 800-LNK-0060 — The effector485 cable's speed: the line per rate, MIND Link per rate and frame size

**Type:** measurement · **Owner:** `LNK` · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** — · **Main task:** [800](800-mind-link.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

The maintainer, 2026-12-16: «мы измеряли скорость и она была невысокой. Проведи тесты с размером кадра и скоростями». He is looking for a faster RS-485 converter meanwhile, so the results must also say what today's converters limit.

What was measured before:
- [800-LNK-0004](800-LNK-0004-mindlink-the-host-tool.md), 2026-10-20, two CH340 converters on the maintainer's PC, `mindlink.exe` on both ends, 1 MiB each way: 38.2 KB/s at 460800 bit/s, damaged frames at 576000, no answer at 921600.
- [800-LNK-0002](800-LNK-0002-usb-serial-ftdi-and-ch340.md), 2026-10-20, the MacBook Pro's CH340 under MIND Core: 200 KB at 36 and 32 KB/s.
- [000-LNK-0050](../issues-done/000-LNK-0050-usb-serial-writes-in-pieces-so-usb-host-serves-its-streams.done), 2026-11-22: the log read at 27.6 and 33.3 KB/s.
- effector485's own traffic lines on LEG9 (December, 460800): puts at 35 to 36 KiB/s with the line 79 to 81 % busy.

Nobody had separated the line's own limit from the protocol's, or tried other frame sizes.

## Plan

On the cable as found on 2026-12-16 (LEG9's CH340 on COM17, the far CH340 on the Orange Pi 4 Pro's Ubuntu as `/dev/ttyUSB0`), with the board lock held and effector485's daemon stopped for the test and started again after it:
1. **The raw line,** no protocol: a 2 MiB random block one way, then the other, at 460800, 921600, 1500000 and 2000000 bit/s (3000000 only if 2000000 is clean). The receiver times first byte to last and the bytes are compared.
2. **MIND Link:** `mindlink serve` on the board, `mindlink.exe` on LEG9, put and get at each rate that carries frames, with `--payload` 256, 512 and 1024 (the largest `linkproto` allows) and the server's `--turnaround` 500, 100 and 0 µs.
3. **Record** the tables here and the findings in `knowledge/`, with the limiting factor and what a faster converter would need.

## Acceptance criteria

- [ ] Raw throughput and error counts per rate and direction, each run naming the converters, rate, block size and repetition.
- [ ] Protocol throughput, retries and hash equality per rate × payload × turnaround.
- [ ] The best reliable setting (what "reliable" meant), its speedup over 460800 with the defaults, and where the limit is, with evidence.
- [ ] Proposals, not changes, for the protocol where it is the bottleneck.

## Related

[800](800-mind-link.md), [800-LNK-0004](800-LNK-0004-mindlink-the-host-tool.md), [800-LNK-0002](800-LNK-0002-usb-serial-ftdi-and-ch340.md), [800-LNK-0018](800-LNK-0018-effector485-traffic.md), [docs/link/effector485.md](../docs/link/effector485.md), [docs/link/protocol.md](../docs/link/protocol.md).
