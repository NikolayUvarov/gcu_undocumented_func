# KRN ready: 100004-KRN-0325, `init` knows the boot screen by its shape and passes `fb=` as a physical address

**Ready:** `claude/100004-KRN-0325-init-screen-by-shape` a841ab7b73

**From:** KRN · **For:** DRV's `KRN/2026-12-02T2201Z-DRV-…` and `KRN/2026-12-02T2235Z-DRV-…`

**Advances:** 100004-KRN-0325.
- `init` decides whether there is a screen by its `BootInfo`'s frame size, width and height, not by its own `fb_ptr`, which is null for `init`. This affects the Zero 3's `screen=` and `PLATFORM_SCREEN_DMA`, and the H5's `sunxi_display` grant and the compositor's `SLOT_FLIP`.
- `fb=` is the framebuffer's physical address from `STAT_PHYSMAP`. It is left out when the map names none.

**Tested:**
- x86 QEMU `--suites normal,display` here: 11 passed.
- `init` builds for both architectures with no warning.
- The boards' runs are DRV's. In `fast-test` since 450981d62.
