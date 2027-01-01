# 205-DRV-0196: the A733's wired card is read when its interrupt comes

**Type:** Improvement · **Owner:** DRV · **Priority:** P2 · **Status:** in progress · **Blocked by:** 205-NET-0146 in `main` · **Roadmap:** D, H / 205 · **Constitution:** MC-3.1, MC-5.4, MC-6.4

## Problem

`a733_gmac` has no interrupt line. It looks at the card every 5 ms, and every millisecond for 12 ms after a frame. So an idle Orange Pi 4 Pro wakes the driver 200 times a second for nothing, and a frame waits up to 5 ms, or up to 1 ms in a conversation. With 205-NET-0146 the network stack no longer adds its own 10 ms to that.

The MAC has a line: SPI 172, `macirq`, the first of the node's four. `init` already checks all four numbers when it binds the card.

## Plan

1. `init` lends the driver that one line, as it does the radio's (205-DRV-0192). If the kernel refuses it, the driver polls as before, and the log says so.
2. The driver asks channel 0 to tell of a received frame and of a fatal bus error, and of nothing else. Each receive descriptor asks for its interrupt. The MAC's own sources stay masked, and its frame counters are masked too: after a reset those ring once half full.
3. An interrupt is let through again only after the pass that cleared what it told of. The line is a level, so a frame that came in between rings at once.
4. With the line, the driver waits 100 ms for a request or a frame. The link is still read over MDIO every 500 ms. It looks after 1 ms while there is work no interrupt tells of: frames held for a ring of the stack's that had no room, or a transmit ring half full.
5. A line that rings eight times in a row with nothing to explain it is left, the card's interrupts are switched off, and the driver polls. The log says so.
6. In a stream (8 frames in 2 ms or more, that is about half of 100 Mbit/s in full frames) the line is not let through: the driver reads the card every millisecond, as it did before, and takes many frames in one pass. From 48 frames in 2 ms on the line rings again, since a pass finds many by itself. The board asked for this rule (below).

## Acceptance criteria

- [x] Host tests: the interrupts enabled, the counters masked before them, all off after a reset; a line left only when nothing explains it eight times in a row; when the driver looks by itself; a stream told from pings and from 1 Gbit/s (`tests/a733_gmac_host.rs`, 20 tests).
- [ ] The board, before and after in one evening: the wakes and the CPU time of an idle machine; the gateway's answers; no ping lost that polling did not lose; no `RANG … FOR NOTHING`.
- [ ] Sustained traffic both ways, as 205-DRV-0140 had it.
- [ ] The driver restarted under traffic, and its line working afterwards.
- [x] KRN's word on `init`: accepted on 2026-12-31 (`DRV/2026-12-31T2131Z-KRN-0196-the-macs-line-yes.md` on `internal-dev-messages`).

## The board, 2026-12-31

Two bench images one after the other: RI16 polls, RI17 listens to the line (its first form, without point 6). The link is 100 Mbit/s here. The comparison is one evening on one board.

| | RI16, polled | RI17, by the line |
|---|---|---|
| 40 s of an idle machine: how often the driver ran (`ps`, RUNS) | 11779 | 1284 |
| the same: its system calls | 61102 | 8639 |
| the same: all eight processors busy, ms | 5089 | 4654 |
| 50 small pings of the gateway, one after another: least, mean, most, us | 657, 935, 1699 | 353, 511, 922 |
| small pings in 12 s, none lost | 11650 | 18900 |
| pings of 1400 bytes in 18 s, none lost, two rounds | 8800, 8850 | 10850, 10900 |
| `netbench` down, KiB/s, three runs | 9766, 10839, 10854 | 8137, 9071, 7884 |
| `netbench` up, KiB/s | 1589, 1514, 1431 | 1540, 1438, 1522 |
| 500 UDP round trips, ms | 1889, 3033, 2414 | 1931, 2044, 2035 |

- The download is slower by the line. A full frame takes 123 us on this link, so nearly every frame had a wake of the driver and one of the stack of its own. In the busiest minute the stack's calls to the card cost 0.069 ms a frame, against 0.029 when the card is polled. Point 6 is meant to answer this; the board has not shown yet that it does.
- The line never rang for nothing eight times in a row.

## Not covered

Interrupts gathered over several frames (the card's receive watchdog), for a stream at 1 Gbit/s. The other three lines of the node.

## Related

[205-DRV-0140](205-DRV-0140-the-a733s-gmac-for-native-effector.md), [205-NET-0146](205-NET-0146-the-loop-woken-by-its-cards.md), [205-DRV-0192](https://github.com/NikolayUvarov/gcu_undocumented_func/tree/claude/205-DRV-0192-the-a733s-radio-by-its-interrupt), [hwdocs/a733-gmac.md](../hwdocs/a733-gmac.md).
