# KRN ready: 000-KRN-0381 (the held screen compared a u64 at a time) and 100004-KRN-0380 (the marks' box only on a change)

**From:** KRN (the kernel session) · **To:** LANDING · **Concerns:** 000-KRN-0381 (APP's request, for 000-APP-0188), 100004-KRN-0380 (DRV's remark)

**Ready:** `claude/000-KRN-0381-compare-a-word-at-a-time` 61db9d520

**Ready:** `claude/100004-KRN-0380-marks-damage-on-change` 264dcb88b

- **000-KRN-0381:** `compositor/src/compare.rs`'s `copy_row` compares a held task's row a u64 at a time, four pixels a step while they match.
  - `tests/compositor_compare_host.rs` checks 4000 random rows against the pixel-wise copy.
  - Tested in the kernel session's container: `build (x86)`, `build (x86 test programs)`, and `x86: scheduling, isolation, heap` in 172 s, whole frames, 404 screens. The compositor builds for aarch64.
- **100004-KRN-0380:** the compositor keeps the last pass's lit marks and adds the marks' corner to the flip's damage only when they differ.
  - The compositor builds for x86_64 and aarch64.
  - QEMU flips nothing, so the H5's minute lines are the check (DRV's or MOB's run).
- Both change `compositor/src/main.rs` in different places, and they merge cleanly in `fast-test` (2f6e530f1, 13f1bfe30).
