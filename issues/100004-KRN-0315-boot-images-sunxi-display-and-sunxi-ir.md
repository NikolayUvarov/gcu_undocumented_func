# 100004-KRN-0315 — Boot images `sunxi_display` and `sunxi_ir` (handoff 45), and `audio_gw` on the aarch64 image

**Type:** `init`, handoff · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-02: made; QEMU suites and the landing left) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0122, 0123, 0124 and 0125 · **Constitution:** MC-3.1, MC-12.3, MC-12.4

## Problem

DRV's drivers for the boards' display engines (`sunxi_display`, 100004-DRV-0122 and 0125) and the H5's IR receiver (`sunxi_ir`, 100004-DRV-0124) are crates in `main` with no boot image, so nothing can start them. `audio_gw`, which DRV taught the H5's codec (100004-DRV-0123), was left off the aarch64 image. In round 197 `sunxi_ir` reached the image through DRV's branch without a place in `BOOT_SERVICES`, and `wm` found a task with no window: DRV-0124 was returned and the crate landed without the image.

## Plan

- **Two boot images** after `sun8i_emac`, last before the shell: `BOOT_IMAGES` 58, `BOOT_HANDOFF_VERSION` 45. `BootInfo` grows by two `ProgramImage`s to 1344 bytes. An older loader is refused by name (MC-12.4).
- **Both configurable** (`CONFIGURABLE`), as every board driver.
- **`sunxi_display` is not started** (`NOT STARTED: NO DEVICE`) until its grants are made (DRV-0125's part for `KRN`, later).
- **`sunxi_ir`** is started by 100004-KRN-0317, **`audio_gw` on the H5** by 100004-KRN-0316.
- **The aarch64 image** carries `audio_gw` (`scripts/build_aarch64.sh`, `scripts/make_usb_image.py`).

## Acceptance criteria

- [x] Host tests: `boot_abi_host` (handoff 45, 58 images, 1344 bytes, the order), `services_host` (the two after `sun8i_emac`, the shell after them, configurable).
- [x] `init` builds for x86 and aarch64, and the three crates for aarch64.
- [ ] QEMU on both architectures: every suite that boots passes; `sunxi_display`, `sunxi_ir` and, on aarch64, `audio_gw` say `NOT STARTED: NO DEVICE`.

## Related

- 100004-KRN-0305: handoff 44, `sun8i_emac`, the same shape.
- DRV's 100004-DRV-0124 return, `LANDING/` on `internal-dev-messages` (2026-12-01).
