# 100005-KRN-0420 — A kernel entered at EL1 with its MMU off, no more CPUs than BootInfo names, and a test kernel's timed PSCI return at a milestone

**Type:** kernel, aarch64 · **Owner:** `KRN` (made by `MOB` on its nitrogen branch, KRN reviews) · **Priority:** P1 · **Status:** reviewed, awaiting the gate (2026-12-25) · **Blocked by:** landing gate · **Roadmap:** H / 100005 · **Constitution:** MC-1.2, MC-12.1, MC-12.3

**Asked by:** MOB, for 100005-MOB-0083 (see [100005-PRT-0024](100005-PRT-0024-an-android-boot-image-front-end-for-the-loader.md)) · **Recorded:** 2026-12-20, by the kernel session

## Problem

- **The MMU.** `mmu::init` sets MAIR, TCR and TTBR0, but the boot CPU never sets `SCTLR_EL1.M`, `C` or `I`: the kernel relies on UEFI having left the MMU on. Entered as the arm64 boot protocol asks, with the MMU and caches off, it would run with translation off. Boot 38's draft shows that state on the phone.
- **The CPUs.** `cpu::prepare` takes every enabled affinity the tree names (`acpi::CPU_COUNT` from `devicetree.rs`) and ignores `BootInfo.cpu_count`. MOB had to hand the kernel a private one-CPU tree (boot 49).
- **No milestone.** The phone has no readable console. A first kernel run needs a milestone that ends in a return to Android which MOB can time, even when interrupts do not work.

## Plan

1. **MMU-off entry.** At the boot CPU's `to_el1`, before allocation:
   - if `SCTLR_EL1.M` is clear, invalidate the TLB and the I-cache;
   - then set M, C and I after the tables, with the barriers the architecture asks;
   - an entry with the MMU on is unchanged.
   - Secondary CPUs already turn their MMU on from the boot CPU's record.
2. **CPUs.** `cpu::prepare` takes at most `BootInfo.cpu_count` CPUs, the boot CPU first. A tree with more says so in one line.
3. **A test kernel's milestone** (a `milestone-reset` feature, never in a release):
   - after the frame pool, the vectors and the first map, the kernel waits a fixed time by polling `CNTVCT`, not by the tick;
   - then it calls PSCI `SYSTEM_RESET` through the tree's conduit;
   - the wait names the milestone, as MOB's probes time their paths.
4. **The budget.** Count the lines and record them in `kernel/size-budget.json`, in a commit of its own, with the reason why each part must be in the kernel (MC-1.2). The milestone feature's lines are outside a release.

## Acceptance criteria

- [ ] **QEMU `virt`,** entered with the MMU off (a raw loader, as `tools/nitrogen_probe/test_virt_entry.py`), reaches init. The usual suites, entered by UEFI, are unchanged.
- [x] **CPUs:** with `cpu_count` 1 and a four-CPU tree, one CPU runs and the line says so. With `cpu_count` 4, all four run.
- [x] **The milestone test kernel** resets by PSCI at its time on QEMU, with interrupts never enabled.
- [x] The kernel budget is recounted, and its entry is reviewed by KRN.

## RAM trial progress, 2026-12-22 UTC

Raw virt with four described CPUs ran one by default and four with the explicit test override. The pre-IRQ build requested reset at 12.20 s. The separate budget recount is 00f90d409. The review and subsequent changes are recorded below.

See the [configuration, results and negative tests](../docs/boards/xiaomi-mi-max3.md#ram-only-loader-and-first-kernel-test-2026-12-22-utc) at 085f09c2a.

## Related

[100005-PRT-0024](100005-PRT-0024-an-android-boot-image-front-end-for-the-loader.md), [100005-KRN-0421](100005-KRN-0421-gicv3-enabled-as-the-architecture-asks.md), [205-KRN-0345](205-KRN-0345-the-mmus-attributes-switched-under-the-firmwares-tables.md).

## Review follow-up, 2026-12-23

PRT and KRN replied in c78c45b25. Use a common early map for EL2 and untranslated EL1 before the first lock. An already translated EL1 keeps its live map. After an uncached store, invalidate the L0 line before the first walk. Handoff 55 makes the AArch64 CPU bound explicit. The syscall ABI remains 49.

## Handset return, 2026-12-23 UTC

One authorized pre-IRQ RAM boot returned to Android automatically.
Seven samples put Android kernel start at 16.371 s median after the
send. Both reasons said `bootloader`. All 2,008 mounted public card
files matched. The reset site is unconfirmed. Interrupts and the RAM
task were outside this trial. See [evidence and limits](../docs/boards/xiaomi-mi-max3.md#physical-return-from-the-pre-irq-package-2026-12-23-utc).

### Timer preflight (2026-12-23 UTC)

PRT and KRN accepted the first return in c24efa98e and agreed to one
RAM-only timer trial. The [packaged checks](../docs/boards/xiaomi-mi-max3.md#handset-package-checks-2026-12-23-utc)
at 4a4e40c56 covered both builds. Android remains the default.
The [single physical timer trial](../docs/boards/xiaomi-mi-max3.md#physical-timer-return-on-nitrogen-2026-12-23-utc)
returned to Android. The 22.394 s median fits the polling interval for
PPI 19. Vector delivery remains untested. All original card file hashes
matched. Two new empty Android-directory files failed strict inventory
equality. No flash or second timer attempt was made.

### PRT and KRN review, 2026-12-25 UTC

KRN accepted the 135-line budget increase (03331fe3f).
The [single RAM init return](../docs/boards/xiaomi-mi-max3.md#physical-ram-init-return-2026-12-25-utc)
fits the predeclared 39 s path on one CPU. The physical result is
indirect. The usual regression suites still need the landing gate.
