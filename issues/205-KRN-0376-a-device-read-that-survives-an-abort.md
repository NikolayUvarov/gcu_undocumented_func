# 205-KRN-0376 — A device read that survives an abort (aarch64)

**Type:** kernel (aarch64), exceptions · **Owner:** `KRN` · **Priority:** P1 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-2.3, MC-12.1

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

- [ ] A QEMU check on aarch64: a read of an address QEMU answers with an external abort returns `Err` and the boot goes on.
- [ ] The suites unchanged on both architectures, and the kernel within its size budget.
- [ ] On a board, the SError path recorded with the firmware and build IDs: for example the A733's controller read with its bus gate closed, only if MOB finds that safe to try. QEMU does not raise an SError for a device read, so the QEMU check is not evidence of this path (MC-12.1).

## Related

- [205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md): its first user.
- [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md): the PCIe host after the firmware.
