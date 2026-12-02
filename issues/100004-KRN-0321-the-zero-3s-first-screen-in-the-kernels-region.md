# 100004-KRN-0321 — The Zero 3's first screen: the kernel makes the boot screen in a region the HDMI scans (ABI 44)

**Type:** kernel, `init`, ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-02: in `main` since round 200, 2ffcee581 (ABI 44); the board's run is MOB's) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's [100004-DRV-0122](100004-DRV-0122-the-zero-3s-hdmi-display.md), point 7 · **Constitution:** MC-1.5, MC-11.1, MC-12.3, MC-12.4

## Problem

The Zero 3's U-Boot has no video, so the loader hands over no screen. `init` then leaves the compositor out (KRN-0297), and the shell has nothing to draw on. 100004-KRN-0320 lets `sunxi_display` light the HDMI monitor from a region of its own. DRV-0122's point 7 asks that this region be the first screen, way A, so that the compositor and programs work unchanged.

## Plan

- **The kernel** (`Scheduler::make_screen`, before `init` starts) acts on a boot with no screen from the firmware and the H616's five display blocks (100004-KRN-0320's nodes):
  - it takes one `MADE_SCREEN` frame, 1920x1080 at 4 bytes, from the frame pool below 4 GiB, zeroed and, where DMA is not coherent, written back;
  - it makes that frame the boot screen: `fb_ptr`, size, stride and `PIXEL_BGR` in its `BootInfo`;
  - it keeps the region with the DMA regions and logs `THE BOOT SCREEN IS THE KERNEL'S`.

  So every task's `BootInfo` shows a screen, and `PLATFORM_FRAMEBUFFER` gives the compositor that region, mapped write-combining (non-cacheable on aarch64, 100004-KRN-0313).
- **ABI 44: `PLATFORM_SCREEN_DMA` (21)** gives the same region as a DMA capability, and only when the kernel made it; elsewhere `ERR_NOT_FOUND`. With it, the driver learns the frame's physical address for the DE.
- **`init`:**
  - with a screen, `sunxi_display`'s `SLOT_MEM` is `PLATFORM_SCREEN_DMA` and its arguments gain `screen=1920x1080`;
  - without one, it gets a region of its own, as in 0320;
  - the compositor starts, as it does wherever there is a screen.
- **The explicit transition (MC-12.4):** a program built for ABI 43 stops with `ABI MISMATCH`, as for every ABI step.

## Acceptance criteria

- [x] Host tests `boot_abi_host`, `runtime` (ABI 44 pinned), `nodes_host`, and the drivers' that take these files.
- [x] The kernel and `init` build for both architectures.
- [x] QEMU on both architectures: every suite that boots passes. No QEMU machine lacks a screen and has the H616's nodes, so nothing changes there. Round 200's gate passed every group on 2ffcee581.
- [ ] On the Zero 3 with an HDMI monitor that takes 1920x1080: the kernel's line, `compositor STARTED`, `sunxi_display`'s mode line, and the shell's window on the monitor (MOB's run). Not claimed until seen.

## Not in this task

- A monitor that does not take 1920x1080: the driver lights none, and the compositor's frame is not shown. Scaling, or a mode chosen at boot, is later (APP's screen-mode request is related).

## Related

- 100004-KRN-0320: the nodes and the grants. 100004-KRN-0297: no compositor without a screen. 100004-KRN-0319: DMA regions from the frame pool.
