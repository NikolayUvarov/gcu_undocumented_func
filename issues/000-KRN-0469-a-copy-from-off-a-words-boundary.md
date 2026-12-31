# 000-KRN-0469 — A copy whose source is off a word's boundary reads whole words

**Type:** performance · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-30) · **Blocked by:** none · **Roadmap:** A / 000 · **Constitution:** MC-12.1

## Problem

DRV's finding of 2026-12-30 (`KRN/2026-12-30T1450Z-DRV-copies-from-uncached-memory-by-bytes.md`). `memcpy` (`common/mem_words.rs`, 000-KRN-0445) writes on the destination's boundary. Where the source is then off its own, the aarch64 targets, built for strict alignment, read each word by eight byte loads. From ordinary memory that costs little; from a driver's DMA region, which the A733 maps uncached, every load is a bus access: 64 KiB by bytes 10.6 to 18.7 ms, by words of 8 bytes 1.26 to 1.82 ms (DRV, image Y of 2026-12-30, 205-DRV-0167). Every driver that copies a frame to or from an odd offset pays it, network drivers above all.

## Plan

On aarch64, where the source is off its boundary: its words are read on their own boundary, each once, and every word written is joined from two neighbours by shifts. Only whole words inside the range are read; the first and the last few bytes are read one by one, so nothing outside the range is touched. No access is wider than 8 bytes. x86 keeps its one unaligned load.

## Acceptance criteria

- [x] The host test copies every length below 200 bytes between every pair of offsets, the bytes around the range unchanged, on the path aarch64 takes; overlapping moves too (`tests/mem_words_host.rs`, 4 of 4, 2026-12-30).
- [x] The loop aarch64 gets loads each word of the source once and stores one word: `ldr`, `lsl`, `orr`, `lsr`, `str` (read in the disassembly, `aarch64-unknown-none-softfloat`, `-C opt-level=2`; the section is 2,552 bytes, within its one page).
- [x] The aarch64 suites pass with it: every aarch64 group of the gate but "aarch64: tools", whose failure is APP's windows on a narrow screen (000-APP-0379), and "aarch64: an update from the previous release" (2026-12-30, on 5bb99790d174, the tree of the round of 2026-12-31 as requested by 20:00 UTC with this change, 000-KRN-0468, 0469 and 0471).
- [x] Measured on a board from uncached memory: the table below (DRV, the A733).

## Related

000-KRN-0445, 205-DRV-0167.

## Progress

2026-12-30: made on `claude/000-KRN-0469-a-copy-from-off-a-words-boundary`: `copy_joined` in `common/mem_words.rs`, taken by `memcpy` on aarch64 and in the host test. `memmove` downwards and `memcmp` still read a word off its boundary by bytes: they work on ordinary memory.

**On the A733** (DRV, 2026-12-30, 16:02 UTC, Orange Pi 4 Pro, bench image AE; `KRN/2026-12-30T1603Z-DRV-0469-measured-on-the-a733-and-0467-made.md`): 64 KiB out of a driver's uncached DMA region, the destination on a word's boundary, microseconds, the least and the most of five rounds, both `memcpy` in one program, every 97th byte compared:

| The source's offset | with this change | `memcpy` of ef0bd8841 |
|---|---|---|
| 0 | 1299–1749 | 1257–1691 |
| 1 | 1344–1827 | 10009–12146 |
| 3 | 1342–1599 | 10130–12629 |
| 4 | 1344–1573 | 10155–11333 |
| 7 | 1321–1511 | 10082–14148 |

It says nothing of the kernel and the other programs of that image, which were built without the change.
