# 205-KRN-0345 — aarch64: the MMU's MAIR and TCR switched while the firmware's tables are live

**Type:** `kernel/src/arch/aarch64/mmu.rs` · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-10) · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-12.1, MC-12.3

## Problem

A review point from MOB (`requests-PRT.md` on its branch, 2026-12-10), for [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

- `mmu::init` writes MIND's MAIR and TCR before it replaces the firmware's TTBR0. The A733's firmware leaves MAIR `0xffbb4400`; MIND's is `0x44ff00`.
- For the instructions between the two writes, the firmware's own table entries are read through MIND's attribute indices. Their memory type and the TCR's fields change under the running code.
- No fault is established. The A733 reached `MIND>` on 2026-12-10 with this code, and QEMU passes. The order is still not one the architecture promises to work.

## Plan

1. **The order.** Install MIND's tables with attributes valid under both sets, or turn translation off (with the caches' maintenance it needs) for the switch: MAIR, TCR, TTBR0, then TLB invalidation and ISB, before translation is on again.
2. **Entry from EL2 and EL1** covered the same way.
3. **The kernel's line budget** stays within its limit, or the raise is a commit of its own.

## Acceptance criteria

- [ ] The aarch64 QEMU suites pass (AAVMF, U-Boot, EL1 and EL2 entry).
- [ ] A host or QEMU check that fails when the order regresses, if one can be made without hardware. If not, the review's reasoning is recorded here.
- [ ] On the A733 (with MOB), `MIND>` again with the change, recorded with the build ID.

## Related

- [205-PRT-0022](205-PRT-0022-the-loaders-copied-kernel-made-visible-to-instruction-fetch.md) (the loader's side of the handoff), [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md).
