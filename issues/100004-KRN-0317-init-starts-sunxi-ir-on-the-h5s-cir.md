# 100004-KRN-0317 — `init` opens the H5's CIR and starts `sunxi_ir`

**Type:** `init` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-02: in `main` since round 200, 2ffcee581; the board run waits for the card's tree to enable the CIR) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's [100004-DRV-0124](100004-DRV-0124-the-h5s-ir-receiver.md) · **Constitution:** MC-3.1, MC-3.7, MC-12.3

## Problem

DRV-0124's `sunxi_ir` needs the CIR's registers, the input privilege, `data/input/` to read, and its reset, clocks and pin opened in the R_PRCM and R_PIO. The CIR's page (0x01F02000) holds R_PIO's registers too (0x01F02C00), so it can only be lent whole with its sharer.

## Plan

- **The nodes:** `hardware::Nodes` keeps the CIR (`allwinner,sun50i-h5-ir`, else `sun6i-a31-ir`), the R_PRCM and the R_PIO; the `PLATFORM NODES` line names `IR`.
- **`ir_open`:** `sunxi_ir/src/cir.rs`'s `H5_OPEN`, in DRV's order, each a `NODE_UPDATE`; then the module clock's register read back.
- **The grants:** the CIR's page with `PLATFORM_MMIO_WITH_SHARERS` in `SLOT_DEV0`; the input privilege in `SLOT_PRIV`; `data/input/` read-only (`scopes_of`); arguments the compatible and `clock=`. No line: the driver polls.
- **The cost (MC-3.1):** `sunxi_ir` holds R_PIO's registers and could change the `PL` port's pins. The Zero Plus2 profile's TCB says so.
- **The volume keys** DRV proposed for the input path (`KEY_VOLUME_UP`, `KEY_VOLUME_DOWN`, `KEY_MUTE`) are an ABI change, left for a separate task.

## Acceptance criteria

- [x] `init` builds for both architectures; `nodes_host` passes.
- [x] QEMU: `sunxi_ir NOT STARTED: NO DEVICE` on both architectures. Round 200's gate passed every group on 2ffcee581.
- [ ] On the Zero Plus2 with the expansion board and the CIR enabled: the R_PRCM's and R_PIO's writes logged, and a remote's key reaching the shell (MOB's or DRV's run). Not claimed until seen.

## Related

- [100004-KRN-0315](../issues-done/100004-KRN-0315-boot-images-sunxi-display-and-sunxi-ir.done): the boot image.
- 100004-KRN-0303: a page lent whole with its sharers.
