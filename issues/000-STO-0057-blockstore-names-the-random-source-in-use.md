# 000-STO-0057 — `blockstore` names the random source in use, not the instruction

**Type:** service (storage) · **Owner:** `STO` track · **Priority:** P2 · **Status:** open (2026-12-11) · **Blocked by:** — · **Roadmap:** track B · **Constitution:** MC-12.3

From KRN's request in `requests-STO.md` (2026-11-30, for [100000-KRN-0279](100000-KRN-0279-random-bytes-on-a-cpu-without-rndr.md)).

## Problem

- **The source a key is made from.** `blockstore/src/main.rs` prints `mind::random::SOURCE`, the processor's instruction (`RNDR` or `RDRAND`), in three places:
  - `VOLUME KEY MADE FROM …` / `… WITHOUT …`;
  - `THE COPY'S VOLUME KEY MADE FROM …`;
  - `NO DOMAIN FOR PID …: NO …`.
- **What KRN changed.** Since 100000-KRN-0279, `mind::random::fill` also takes the kernel's generator, which the loader's seed started. The boards' A53s have no RNDR, so their keys come from that generator.
- **What the log says there.** The Zero 3's store logs `VOLUME KEY MADE FROM RNDR`. That is a claim the log makes that is not so (MC-12.3).

## Plan

1. Print `mind::random::source()` in those lines: the instruction when the processor has it, else `SEED`.
2. In the `tls` suite's seed check, a processor without the instruction booted from the loader's seed: the store's volume key, made at the first boot, says `FROM SEED`.
3. `docs/storage` says a key is random from either source, and which one the log names.

## Acceptance criteria

- [ ] The three lines print `mind::random::source()`.
- [ ] The seed check reads `[BLOCKSTORE] VOLUME KEY MADE FROM SEED, …` on x86 (`qemu64`) and aarch64 (`cortex-a72`).
- [ ] The store suites, which read `VOLUME KEY MADE FROM \w+`, still pass on x86 and aarch64.

## Related

- [100000-KRN-0279](100000-KRN-0279-random-bytes-on-a-cpu-without-rndr.md): random bytes on a processor without RNDR.
