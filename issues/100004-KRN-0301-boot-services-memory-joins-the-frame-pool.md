# 100004-KRN-0301 — The firmware's boot-services memory joins the frame pool after the exit

**Type:** kernel (`kernel/src/frames.rs`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-11-29) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-12.1, MC-12.3

## Problem

MOB, on the Orange Pi Zero Plus2 (H5, 512 MiB), 2026-11-29:
- `free` gives `MEMORY: 315 MIB`;
- `physmap` shows about 113 MiB as `boot code`, U-Boot's boot-services code (`0x58f3d000` 16472K, `0x59f54000` 65584K, `0x5df70000` 33344K).

`frames::init` takes only conventional memory (UEFI type 7). The UEFI specification lets an OS use boot-services code and data (types 3 and 4) once `ExitBootServices` has returned. So on this board a fifth of the memory is never used. This is not on purpose.

## Plan

1. **Take types 3 and 4 as well,** but only after the kernel has read everything the firmware handed over that may lie in them: the device tree (aarch64), the memory map and the configuration tables. Each of these is either copied first or its range is kept out, as `outside_reserved` keeps others.
2. **A boot line** names how many MiB came from the firmware's boot-services ranges.
3. **Tests:**
   - QEMU, both architectures: OVMF and QEMU's EFI both leave boot-services ranges, and the suites run as before with more free memory;
   - the H5's `free`, when MOB has a card from this.

## Acceptance criteria

- [ ] QEMU x86 and aarch64: the boot line shows the ranges taken, and every suite that boots passes.
- [ ] Nothing the kernel reads after the exit lies in a range it took (the device tree's copy checked by a test).
- [ ] On the Zero Plus2, `free` shows about 113 MiB more (MOB's run). Not claimed until seen.

## Related

- 100004-PRT-0020 (the same run; on `claude/100004-PRT-0020-the-watchdog-backs-the-reboot` until it lands).
