# 100004-KRN-0302 — `init` starts `usb_host` for an EHCI without an xHCI: the boards' EHCI nodes and a PCI EHCI alone

**Type:** `init` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-11-29: in `main` since round 191, with 0303; the boards' run left) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0067 · **Constitution:** MC-3.1, MC-12.3

## Problem

DRV asked on 2026-11-29 (`KRN/2026-11-29T1825Z-DRV-for-100004-drv-0067-…` on `internal-dev-messages`, point 1).

`usb_host` runs with EHCI and no xHCI since 100004-DRV-0067's phase 1. `init` still starts it only when it finds an xHCI: `platform::find_device(0x0C_03_30, …)?` in `init/src/main.rs` ends the arm with `NotFound`. So:
- a machine with a PCI EHCI alone gets no USB;
- the boards get none either, as their controllers are device-tree nodes.

The boards' nodes, from the trees in `tests/data/fdt/`:
- the H5 (Zero Plus2): `allwinner,sun8i-h3-ehci`;
- the H618 (Zero 3): `allwinner,sun50i-h616-ehci`;
- the A64 (PinePhone): `allwinner,sun50i-a64-ehci`.

A platform node's record keeps only its first compatible string, which is the SoC's own, so `init` matches these three and not `generic-ehci`. The H5's tree enables EHCI0 alone (`usb@1c1a000`). EHCI1 is disabled and so is not in the table.

## Plan

1. **`usb_host`'s arm takes what there is:**
   - with an xHCI, as now;
   - without one, it still starts when there is a PCI EHCI (class 0C:03:20) or an enabled board EHCI node.
   - `SLOT_DEV0` and `SLOT_MEM` stay empty without an xHCI. DRV's phase 1 reads that as EHCI alone.
2. **The EHCI slots** (`mind::usb::EHCI`, two pairs):
   - PCI EHCIs first, then the nodes, in table order;
   - each a register window and its own DMA region (`EHCI_DMA_BYTES`);
   - a node's window is its range 0, through `PLATFORM_MMIO`, and on the boards needs 100004-KRN-0303;
   - a window refused is logged, as the PCI ones are, and the next is tried.
3. **`hardware.rs`:** a list `SUNXI_EHCI` of the three compatibles, and the count of EHCI nodes on the `PLATFORM NODES` line.
4. **Tests:**
   - QEMU x86 with `-device usb-ehci` and no xHCI: `usb_host` starts, and its EHCI line shows the port;
   - aarch64 `virt` has no EHCI node, so a host test of the node match against the three trees;
   - `trial_check`'s "disk with no driver" relies on `usb_host` not driving an EHCI without an xHCI, so it moves to a bus no driver takes.

## Acceptance criteria

- [x] With an EHCI and no xHCI, `usb_host` starts and holds each EHCI's window and DMA region; with an xHCI, nothing changes.
- [x] The three boards' EHCI nodes are matched (host test on their trees); the window is granted once 100004-KRN-0303 is in. (`nodes_host` on the three trees; 0303 landed in the same round. The grant on a board is criterion 4.)
- [x] QEMU: the x86 case above passes (and the same on aarch64), and the normal and USB suites pass as before.
- [ ] A board's `usb_host` sees a device on its EHCI (DRV's and MOB's run). Not claimed until seen.

## Progress

2026-11-29, on `claude/100004-KRN-0302-the-boards-ehci`, after 0303's commit:

- **`hardware::platform_nodes`** keeps up to two EHCI nodes of `SUNXI_EHCI`. For each it also keeps whether every node with registers in its page is `nodes::usb_block`. The `PLATFORM NODES` line names them (`EHCI a b`).
- **`usb_host`'s arm.** It is not started only with no xHCI, no PCI EHCI and no EHCI node. Without an xHCI, `SLOT_DEV0` and `SLOT_MEM` stay empty. PCI EHCIs fill `mind::usb::EHCI`'s slots first, then the nodes: `PLATFORM_MMIO_WITH_SHARERS` when their page is their block's alone, else `PLATFORM_MMIO`, which refuses a shared page and is logged.
- **`trial_check`'s stick** moves from EHCI to VirtIO SCSI, which OVMF boots and no driver of the system takes.
- **`ehci_alone_check`,** in the `ehci` suite on x86: `usb-ehci` and a keyboard with no xHCI; `usb_host` runs, finds the port and the keyboard types. aarch64's VM always has a VirtIO keyboard on `main`, so it is skipped there until DRV's `virtio_input` switch lands.
- `docs/profile/bootstrap.md`'s `usb_host` row and the README updated.
- DRV's phase 1 (`claude/100004-DRV-0067-ehci` 1ffee7388) is merged in: it is what lets `usb_host` run without an xHCI. This branch lands after DRV's request. Its `virtio_input` switch lets the check run on aarch64 too.
- **Tested on the machines:**
  - a33bcf33e4: x86 keys, shell, tools, with the EHCI suites, and x86 boot, display, shell, memory, clock, with `trial_check` on VirtIO SCSI (acc1); aarch64 programs, shell and four CPUs, with the EHCI suites (pcu);
  - 32fadc529f: host tests (x32-2).
- The board nodes' match is shown by `nodes_host` on the three trees (0303); a board's EHCI window and a device on it wait for DRV's and MOB's run.
- **Landed** in round 191, with 0303, 0304 and DRV's phase 1: `main` 9abcbf7fac, gate 64 of 64 groups. DRV and MOB told on 2026-11-29.


### Board run on the H5, 2026-12-13 (MC-12.1)

On release **202612130843**, exact `main` 7ffb81e37, installed through Effector (operation `20261213084400.337561922_001223`, slot B confirmed 40 s after ready) on the maintainer's Orange Pi Zero Plus 2 H5 with its expansion board and its card (U-Boot 2026.10 of Oct 05 2026, TF-A BL31 v2.15.0, SDHC MID 0x28 OEM "BE", 30535 MiB), Wi-Fi CoolNet2 on channel 8; console FTDI on LEG9 COM16 at 115200; system log `log:boot0110.log` and the console's capture in the bench's archive (`logs-2026-12-13/h5/`): `usb_host` starts with the three EHCI nodes alone (`EHCI 0/1/2: A PLATFORM NODE'S REGISTERS, NOT ON PCI`, each with its OHCI companion), and holds each window. No device was plugged in on this run, so criterion 4 is not shown on `main`; the Logitech receiver set up on OHCI 1 on 2026-12-08 was on the combined branch `codex/100004-DRV-0125-h5-tearing` 3d5312f92, not `main`. A device in each port is asked of the maintainer.

## Related

DRV's 100004-DRV-0067; [100004-KRN-0303](100004-KRN-0303-a-usb-blocks-shared-page-lent-whole.md); [100004-KRN-0304](../issues-done/100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.done); 213-KRN-0099 (the second xHCI).
