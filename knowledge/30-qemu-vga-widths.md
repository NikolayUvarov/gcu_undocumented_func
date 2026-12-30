# QEMU's VGA shows a width rounded down to a multiple of 8

What [100005-APP-0204](../issues/100005-APP-0204-wms-scale-on-a-phone.md) found while checking `wm` at a phone's sizes in QEMU. It holds for QEMU's `VGA` device (the Bochs display interface) as it is set below. It says nothing about a phone's panel, `virtio-gpu` or `ramfb`, which were not tried (MC-12.1).

## What was seen

- **Configuration.** This track's container, x86-64, QEMU 8.2.2 (`Debian 1:8.2.2+ds-0ubuntu1.20`) under TCG, OVMF from Ubuntu's `ovmf 2024.02-2ubuntu0.10`.
  - The device: `-vga none -device VGA,xres=1650,yres=720,vgamem_mb=64`.
  - The loader asked for the same mode through `data/displays.txt` (`mode first 1650x720`).
- **The guest's side.** The compositor logged `[COMPOSITOR] SCREEN 1650X720, STRIDE 1650, FORMAT BGR`: the firmware gave it a mode 1650 pixels wide, 1650 pixels a line.
- **`wm`'s side.** At 200 % `wm` logged `[WM] SCALE 200%: CELLS OF 16X32 PIXELS, 103X22 OF THEM`. Its own grid was right.
- **QEMU's side.** QMP's `screendump` was 1648 × 720.
  - Read as 16 × 32 cells, nearly every cell was `?` (no glyph of the font matched).
  - The long lines of Settings' frame (`═`) slanted across the rows.
  - Each pixel row is shifted 2 pixels from the one above it: the guest writes 1650 pixels a line, and QEMU shows 1648 a line.
- **The same check at 720 × 1650** (upright) showed the screen whole. The `screendump` was 720 × 1650, and every check of the screen's text passed.

Source: the `phone` check in `tests/qemu_smoke.py`, three runs on 2026-12-23. The first two failed as above: the second asserts the dump's size and stopped on `('1648 720', 1650, 720)`. The third ran at 1648 × 720 and passed.

## Why

QEMU's `hw/display/vga.c` at tag `v8.2.2`, function `vbe_fixup_regs` (MIT licence):
- **The width.** It rounds the width the guest writes down to a multiple of 8 (`r[VBE_DISPI_INDEX_XRES] &= ~7u;`, line 605). It does the same to the virtual width (line 612), from which the device takes its line length.
- **The height.** It is not rounded. It is only bounded by the device's maximum and by its video memory.

So with 1650 the device scans out lines of 1648 pixels. The guest writes lines of 1650, at the stride the firmware gave it.

Not examined: why OVMF gives the guest 1650 and not the width the device took.

## What the project does with it

- **Across: 1648 × 720.** The `phone` check (in the `tablet` suite, or `--suites phone` alone) uses 1648 × 720 for a phone turned across. At 200 % that is 103 × 22 cells, the same grid as 1650 × 720. 1650 × 720 itself is covered by the host test `settings_reflow_on_a_phone` in `tests/wm_host.rs`.
- **The size checked first.** The check now asserts that QEMU's screen is the size the guest was given before it reads any text. A width QEMU rounds then fails at once, naming both sizes, not as a screen that cannot be read.
- **Other sizes.** A screen asked of QEMU's VGA for a check should have a width that is a multiple of 8. The `latency` suite's 3440 × 1440 and the `reef` suite's 1920 × 1080 are.
