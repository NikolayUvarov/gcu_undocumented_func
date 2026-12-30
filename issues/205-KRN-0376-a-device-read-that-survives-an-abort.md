# 205-KRN-0376 — A device read that survives an abort (aarch64)

**Type:** kernel (aarch64), exceptions · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-13: made on `claude/205-KRN-0376-a-contained-device-read`) · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-2.3, MC-12.1

## Problem

[205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md) asks for reads of the A733's PCIe controller that fail without taking the machine down: a controller left unclocked, or a link that dropped, may answer a load with an abort.

- The kernel has no such read today.
- It runs at EL1 with every exception masked, SError included (`daifset, #0xf`).
- An SError raised by a device read stays pending until something unmasks it, and it is then taken far from the read.

## Plan

1. **One kernel function, `platform::read_contained(at) -> Result<u32, Fault>`,** a 32-bit device load at one marked instruction:
   - **a synchronous data abort** at that instruction returns `Err` and resumes after it, with the fault's syndrome in the error;
   - **an SError:** after the load, `dsb sy` and `isb`, then a short window with SError unmasked, under a per-CPU flag. An SError taken in that window is recorded and returns `Err`.
   - Any other abort is handled as today.
2. **Only the kernel calls it:** no system call, and no ABI change.
3. **Every use is logged** with the register and the fault.

## Acceptance criteria

- [x] A QEMU check on aarch64: a read of an address QEMU answers with an external abort returns `Err` and the boot goes on. 2026-12-13, the kernel session's container, `aarch64: boot and fault containment` passed in 320 s after `build (aarch64)`: `CONTAINED READ TEST AT 0x9000FE0: 0x00000011` (the PL011's PeriphID0) and `AT 0x9001000: SYNCHRONOUS ABORT (ESR 0x96000010)`, a synchronous external abort at EL1 (EC 0x25, DFSC 0x10), then `[INIT] READY`.
- [ ] The suites unchanged on both architectures, and the kernel within its size budget.
- [ ] On a board, the SError path recorded with the firmware and build IDs: for example the A733's controller read with its bus gate closed, only if MOB finds that safe to try. QEMU does not raise an SError for a device read, so the QEMU check is not evidence of this path (MC-12.1).

## Progress (KRN, 2026-12-13)

- **`kernel/src/arch/aarch64/platform.rs`:** `read_contained(at)` calls `contained_read_word`, a few lines of assembly.
  - The load is at `contained_load`; then `dsb sy` and `isb`.
  - A window between `contained_window` and `contained_window_end` unmasks SError alone (`daifclr #4`, `isb`, `daifset #4`).
  - `contained_resume(pc)` sends a fault at the load to `contained_abort`, and an SError taken in the window to `contained_serror`. Each returns its kind in x1.
- **`report.rs`'s `resume_after_fault`** asks `contained_resume`; it was `None` on aarch64. The kernel's fault path already resumes there without its lock, as x86's checked MSR read does.
- **`context.rs`'s `resume_at`** sets ELR and puts the syndrome in x2. It was empty on aarch64.
- **An SError at EL1** reaches the kernel only inside that window, since the kernel runs with SError masked. Elsewhere it is a kernel exception as before. The SError is contained whatever its syndrome says: the cores here have no RAS syndrome to tell a containable one.
- **The test kernel** (`contained-read-test`, built by `scripts/build_aarch64.sh --fixtures`) reads QEMU virt's PL011 ID register and the unassigned page after it, after `cpu::prepare`. `tests/aarch64_smoke.py` checks both lines and that the boot reaches init.
- **The kernel's size** grows by 31 lines. The budget is raised in a commit of its own, after 100004-KRN-0367's raise lands, since both change `kernel/size-budget.json`.

## Related

- [205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md): its first user.
- [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md): the PCIe host after the firmware.
