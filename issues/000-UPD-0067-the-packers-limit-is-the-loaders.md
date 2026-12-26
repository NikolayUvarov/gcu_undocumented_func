# 000-UPD-0067 — The image packer holds a program to the bootloader's 4 MiB, which is not the program's limit

**Type:** tools, tests · **Owner:** `UPD` · **Priority:** P1 · **Status:** waits for the gate (2026-12-26) · **Blocked by:** — · **Roadmap:** track A (the gate) · **Constitution:** MC-12.3

**Found by:** the landing gate `r261` (2026-12-26), stopped red by it

## Problem

- `scripts/make_usb_image.py` refuses every file of the volume above 4 MiB: "The current bootloader's ELF read buffer is 4 MiB". That holds for the kernel and the boot services, which the bootloader reads into that buffer. A program is read by the service `loader`, up to `IMAGE_MAX`, 512 MiB (262-KRN-0292).
- `read.elf` has grown to 4,293,728 bytes on x86-64 with APP's 266-APP-0337 in the round's candidate (0626fededfb2), 99,424 bytes above. It runs: its checks passed in the same gate ("x86: files and block writes", acc2, 2458 s). The ISO's suite, the USB images and a release's bundle could not be made with it.
- "x86: keys, shell, tools" failed on pcu and again alone on x32, in the `iso` suite. APP's request changed nothing wrong: the limit is the packer's.

## Plan

1. The packer holds what the bootloader reads to `BOOT_FILE_MAX`, 4 MiB, and a program to `APPLICATION_MAX`, 64 MiB. The check that reads an image back takes the larger one.
2. The host test compares `BOOT_FILE_MAX` with the bootloader's own constant, packs a program of 4,293,728 bytes, and expects a kernel and a boot service of 4 MiB and a byte refused.

## Acceptance criteria

- [x] `tests/usb_image_test.py` passes, and fails with the packer of before (2026-12-26, this session's container).
- [x] The `iso` suite and the group "x86: USB image" pass with a `read.elf` above 4 MiB: on the candidate 0626fededfb2 with this change (4,293,728 bytes; 2026-12-26, this session's container, x86-64, QEMU 8.2.2 under TCG).
- [ ] The groups that pack an image pass in a round's gate, on x86-64 and aarch64.

## Related

[262-KRN-0292](262-KRN-0292-programs-larger-than-8-mib.md) (a program's own limit), [175-PRT-0007](../issues-done/175-PRT-0007-image-lists-programs-after-the-build.done) (the host test).
