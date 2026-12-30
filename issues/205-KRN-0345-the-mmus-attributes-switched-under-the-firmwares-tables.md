# 205-KRN-0345 — aarch64: the MMU's MAIR and TCR switched while the firmware's tables are live

**Type:** `kernel/src/arch/aarch64/mmu.rs` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-12.1, MC-12.3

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
- [x] A host or QEMU check that fails when the order regresses, if one can be made without hardware. If not, the review's reasoning is recorded here. None can: see below.
- [x] On the A733 (with MOB and DRV), the board starts again with the change, recorded below.

## Progress — 2026-12-30

On `claude/205-KRN-0345-the-mmu-off-while-its-attributes-change`, in `mmu::enable`:

- **The order:** the code's lines written back to memory; every exception masked; translation off; MAIR, TCR and TTBR0; the TLB's entries for EL1 dropped; translation on; the exceptions as they were. Before, MAIR and TCR changed first, and TTBR0 only in the call after.
- **Why translation goes off.** The alternative is one MAIR valid for both sets of tables. The firmware's indices are its own: the A733's MAIR is `0xffbb4400`, so its index 1 is non-cacheable where ours is write-back. No single value serves both.
- **Why nothing breaks while it is off:**
  - the kernel runs at its physical address, so the next instruction is where it was;
  - between the two writes of SCTLR there is no load, store or call, so no data goes past the cache;
  - instructions are then fetched without translation, from memory or a cache below it, so the lines that hold them are cleaned first.
- **The ways in:**
  - at EL1 with the firmware's MMU on (AAVMF on `virt`, the A733): the case this is for;
  - at EL2 (`to_el1`), or at EL1 with the MMU off (the Android front end): `to_el1` already runs on tables of our own with the same MAIR and TCR, and `mmu::enable` then only changes to the full map;
  - the other CPUs start with the MMU off and set all three before they turn it on (`ap_boot`).
- **No check that fails when the order regresses.** QEMU has no caches and takes the attributes of an entry when it walks it, so the old order passes there too. The reasoning above is what stands for it.
- **The kernel's size** is unchanged, 10 178 lines.
- **Booted to `[INIT] READY`** in QEMU 8.2.2 (TCG, AAVMF, 1 CPU, this session's container), the whole image built from the branch: entered at EL1 on `max` and `cortex-a53` with a GICv3, at EL2 on `max` with a GICv3 and on `cortex-a72` with a GICv2.
- **Suites, the same image and container** (aarch64, TCG):
  - `shell`, `bench` and `devicetree` on 4 CPUs: passed;
  - `smp` on 4 CPUs entered at EL1 with a GICv2, at EL2 with a GICv3, and at EL2 under U-Boot from a device tree on a `cortex-a53`: passed;
  - `shell` and `smp` on 1 CPU: passed;
  - `smp` and `normal` on 4 CPUs with a GICv3 at EL1: every check passed up to the last of `normal`, which asks the image for its branch and commit. This image was built without them.
- **On the machines,** in one tree with other branches of KRN's, NET's and UPD's (25743880c1, 2026-12-30; acc1, acc2, x32, x32-2), these aarch64 groups passed: boot and fault containment, programs with four CPUs, 16 CPUs, GICv2 with GICv2m, RAM above 4 GiB, the board from a device tree under U-Boot, the updater and the modes, the USB image. The round's gate runs them again on the candidate.
- **On the A733** (Orange Pi 4 Pro, MOB and DRV, 2026-12-30 14:16 UTC; `KRN/2026-12-30T1418Z-MOB-DRV-0345-starts-on-the-a733.md` on `internal-dev-messages`), this branch merged into a bench kernel, 034176655, not published; image SHA-256 `1d0d2c24…`, log `3be52fbd…`, both kept by MOB:
  - the firmware entered at EL1 with MAIR `0xffbb4400`, TCR `0x280803518`, SCTLR `0x30d0180d`;
  - after the switch all 8 CPUs ran tasks, three USB controllers moved whole camera frames by DMA (138, 171 and 98, none broken), Wi-Fi joined, and the Effector agent was online 43 s after the reboot command;
  - the bench kernel also armed the board's watchdog before the switch, as nobody was beside it. `enable` itself was this branch's.
  - It is one start of one board, and no start is known where the old order failed.

## Related

- [205-PRT-0022](205-PRT-0022-the-loaders-copied-kernel-made-visible-to-instruction-fetch.md) (the loader's side of the handoff), [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md).
