# 100004-KRN-0320 — The Zero 3's HDMI: the kernel adds the H616's display nodes; `init` opens their clocks and lends them to `sunxi_display`

**Type:** kernel, `init` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-02: in `main` since round 200, 2ffcee581; the board's first light is MOB's) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's [100004-DRV-0122](100004-DRV-0122-the-zero-3s-hdmi-display.md) · **Constitution:** MC-1.5, MC-3.1, MC-12.1, MC-12.3

## Problem

DRV-0122's `sunxi_display` drives the Zero 3's DE33, TCON and DW-HDMI. U-Boot's tree for the board names none of those blocks, and U-Boot opens none of their clocks (`CONFIG_VIDEO` off). The request to `KRN` lists:
- the nodes;
- DRV's 14 clock and SRAM writes, with the PLL's lock;
- the stop before a restart;
- the slots and arguments;
- an 8 MiB region;
- the first screen (point 7).

## Plan

- **The nodes (point 1, way a):** `Nodes::add_h616_display` adds `common/nodes.rs`'s `H616_DISPLAY`, the five blocks at Jernej Skrabec's ranges with no line. It acts only on a tree with the H616's CCU and none of them. The aarch64 kernel calls it after the tree's own nodes and logs `THE H616'S 5 DISPLAY BLOCKS ADDED AS NODES`.
- **The writes (points 4, 5):** `init` takes `sunxi_display/src/ccu.rs` as it is (`#[path]`, as `cir.rs` for `sunxi_ir`), so there is no copy to drift.
  - `display_open` makes `OPEN` in order. After `WAIT_LOCK_AFTER` writes it reads PLL_VIDEO0's lock for up to 10 ms; without the lock the service is not started.
  - It then reads PLL_VIDEO0 and TCON_TV0_CLK back and passes the TCON TV's rate as `clock=`.
  - On a restart, `STOP` comes first.
- **The grants (point 6):** a server endpoint (slot 1), the DE (2), HDMI (3), the PHY (4), an 8 MiB DMA region (5, from the arena: not over 8 MiB), TCON TOP (7) and TCON TV 0 (8).
- **The arguments:** `allwinner,sun50i-h616-dw-hdmi clock=<kHz>`, and ` pattern` with `display-test` in `link.conf`, as on the H5.
- **The profiles:** the Zero 3's puts `sunxi_display` and the DE in the memory TCB (point 9). The IOMMU stays undriven.

## Acceptance criteria

- [x] Host test `nodes_host`: the Zero 3's tree gets the five nodes once, each sharing no page; the Zero Plus2's, the PinePhone's and `virt`'s get none. `sunxi_display_host` passes with `ccu.rs` unchanged.
- [x] The kernel and `init` build for aarch64, and `init` for x86.
- [x] QEMU on both architectures: every suite that boots passes; `sunxi_display NOT STARTED: NO DEVICE`. Round 200's gate passed every group on 2ffcee581.
- [ ] On the Zero 3 with an HDMI monitor and `display-test`:
  - the kernel's line and `init`'s 14 `NODE_UPDATE` lines;
  - `PLL_VIDEO0` locked;
  - the driver's mode line;
  - a pattern on the monitor (MOB's run).

  Not claimed until seen.

## Not in this task

- **Point 7, the region as the first screen**, so that the compositor and the shell use it (way A: the kernel's boot screen and a capability of it for the driver, an ABI change; or way B, `display.wit` 1.6). The next task.

## Related

- 100004-KRN-0315: the boot image. 100004-KRN-0319: the H5's flip. 100004-KRN-0305: `NODE_UPDATE`, the EMAC's writes.
