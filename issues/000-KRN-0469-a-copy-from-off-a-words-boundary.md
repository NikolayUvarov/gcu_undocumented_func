# 000-KRN-0469 — A copy whose source is off a word's boundary reads whole words

**Type:** performance · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-30) · **Blocked by:** none · **Roadmap:** A / 000 · **Constitution:** MC-12.1

## Problem

DRV's finding of 2026-12-30 (`KRN/2026-12-30T1450Z-DRV-copies-from-uncached-memory-by-bytes.md`). `memcpy` (`common/mem_words.rs`, 000-KRN-0445) writes on the destination's boundary. Where the source is then off its own, the aarch64 targets, built for strict alignment, read each word by eight byte loads. From ordinary memory that costs little; from a driver's DMA region, which the A733 maps uncached, every load is a bus access: 64 KiB by bytes 10.6 to 18.7 ms, by words of 8 bytes 1.26 to 1.82 ms (DRV, image Y of 2026-12-30, 205-DRV-0167). Every driver that copies a frame to or from an odd offset pays it, network drivers above all.

## Plan

On aarch64, where the source is off its boundary: its words are read on their own boundary, each once, and every word written is joined from two neighbours by shifts. Only whole words inside the range are read; the first and the last few bytes are read one by one, so nothing outside the range is touched. No access is wider than 8 bytes. x86 keeps its one unaligned load.

## Acceptance criteria

- [ ] The host test copies every length to 200 bytes between every pair of offsets, guards around both, on the path aarch64 takes; overlapping moves too.
- [ ] The number of loads from the source is about one for eight bytes, counted in a test.
- [ ] Measured on a board from uncached memory (DRV's table for the A733).

## Related

000-KRN-0445, 205-DRV-0167.
