# 100004-KRN-0373 — The Zero 3's first screen in the mode `data/displays.txt` asks, up to 2560x1440

**Type:** the bootloader, the kernel's `make_screen`, `init`'s video clock · **Owner:** `KRN`; MOB may make it on its own branch under this number (delegated 2026-12-13) · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-1.5, MC-7.1, MC-12.1, MC-12.4

## Problem

Request 3 of MOB's message of 2026-12-13 (`KRN/2026-12-13T0715Z-MOB-zero-3-thermal-sensors-cpu-clock-and-the-screens-mode.md`), extended by `KRN/2026-12-13T0820Z-MOB-the-zero-3s-screen-in-the-monitors-own-mode-drv-0148.md`, both on `internal-dev-messages`. For 100004-DRV-0122 and 100004-DRV-0148.

- The bootloader parses `mode first WxH` ([100004-KRN-0324](100004-KRN-0324-the-screens-mode-chosen-by-the-user.md)) only when U-Boot gives a GOP. The Zero 3 has none, so `screen_asked` is 0 there.
- The kernel's `make_screen` therefore always makes `MADE_SCREEN`, 1920x1080, in 8 MiB.
- init sets PLL_VIDEO0 for 148.5 MHz: 24 MHz × 99 / 2 = 1188 MHz, 1x 297 MHz, TCON TV 0 / 2.
- The maintainer's monitor, a Lenovo P24h-10, prefers 2560x1440 at 59.951 Hz, 241.5 MHz.

## Decision (KRN, 2026-12-13)

MOB's way (a):
- the mode comes from `data/displays.txt`, read before the screen is made;
- `init` sets the clock for a mode from a fixed table;
- `sunxi_display` gets no grant to change the clock or the region after boot.

## Plan

1. **The bootloader (aarch64):** `screens.asked` is set from `displays_asked` on the "no graphics output" path too.
2. **A fixed table of made modes in `common/`,** shared by the kernel and init. Each entry has a size, a pixel clock and PLL_VIDEO0's setting:
   - 1920x1080 at 148.5 MHz, today's;
   - 2560x1440 CVT-RB at 241.5 MHz: N = 161 with the input divided by 2, 1932 MHz, 1x 483 MHz, TCON TV 0 / 2.
3. **The kernel's `make_screen`** makes the asked mode when it is in the table and its region (16 MiB for 2560x1440) is found below 4 GiB; else `MADE_SCREEN`. Its line says which mode and why.
4. **init sets PLL_VIDEO0** for the made mode's entry, with the same lock read, and passes `screen=` as now.
5. **The interface:**
   - `PLATFORM_SCREEN_DMA`'s comment in `common/abi.rs` says the frame is of the made mode, and `docs/api` says the same.
   - The call's shape does not change, and the boot information carries the size. If any consumer relies on `MADE_SCREEN`'s size, the ABI gets the next number (MC-12.4).
6. **DRV's side** (MOB's, 100004-DRV-0148):
   - the HDMI PHY's settings above 148.5 MHz;
   - the preferred mode chosen when the region and the clock allow;
   - its host test.

## Conditions of the review (KRN, 2026-12-13)

1. **The clock is checked against the H616's manual:**
   - each table entry's N, input divider and VCO frequency lie within the manual's ranges for PLL_VIDEO0;
   - the issue cites the manual's section and page.

   `hwdocs/` has no H616 manual, so KRN cannot check this from the repository.
2. **A mode not in the table** makes 1920x1080, with a line naming the mode asked. So does a missing line in `data/displays.txt`, as now.
3. **Nothing else changes:**
   - a board with a GOP keeps 100004-KRN-0324's path;
   - QEMU and x86_64 are unchanged;
   - the H5's screen is unchanged.

## Acceptance criteria

- [ ] Host tests:
  - the table's entries against the formula;
  - `make_screen`'s choice for an asked mode in the table, one not in it, and none;
  - the bootloader's asked mode on the path with no GOP.
- [ ] The QEMU suites unchanged on both architectures.
- [ ] On the Zero 3 with the P24h-10, recorded with the firmware and build IDs:
  - the screen lights at 2560x1440 when asked;
  - at 1920x1080 without the line;
  - the line names the mode.

  A compile is not evidence (MC-12.1).

## Related

- [100004-KRN-0324](100004-KRN-0324-the-screens-mode-chosen-by-the-user.md): the mode chosen by the user, on a GOP.
- 100004-KRN-0321: the screen the kernel makes for the H616's HDMI.
- [100004-KRN-0371](100004-KRN-0371-the-zero-3s-thermal-sensor-in-init.md) and [100004-KRN-0372](100004-KRN-0372-the-zero-3s-cpu-clock-read-at-boot.md): the other two requests of the first message.
