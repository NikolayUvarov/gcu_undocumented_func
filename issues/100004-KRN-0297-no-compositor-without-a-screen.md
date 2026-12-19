# 100004-KRN-0297 — No compositor on a machine with no screen

**Type:** `init` · **Owner:** `KRN` (the kernel session) · **Priority:** P1 · **Status:** in progress (2026-11-29: landed in round 188 (`main` 21c05341d2), with PRT-0019; the gate passed 64 groups. The board's run is MOB's) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-6.4, MC-12.1

## Problem

MOB's message of 2026-11-29 (`KRN/2026-11-29T1003Z-MOB-the-orange-pi-zero-3s-first-boot-…` on `internal-dev-messages`), from the Orange Pi Zero 3's first boot:

- The board has no screen. The loader starts without one: `BOOT: NO GRAPHICS OUTPUT: STARTING WITHOUT A SCREEN` (100000-PRT-0009).
- `init` still starts the compositor. It exits at once (`[COMPOSITOR] NO FRAMEBUFFER MAPPING`).
- `init` restarts it three times, quarantines it, starts it again 60 s later, and so on for as long as the board runs.
- So the log fills, and each round costs a process start.

## Plan

1. `init` leaves the compositor out when the boot information gives no screen (`screen_mib` 0, from the loader's width, height and stride). Its line is `[INIT] compositor NOT STARTED: NO SCREEN`, and it is marked missing, as a service with no device is.
2. The services that hold a client of the compositor still get one: the keeper's copy, so their calls fail with `ERR_PEER`, as while a compositor restarts.
3. A QEMU check: `virt` with no display device at all (`headless_board_check` in the `devicetree` suite).

## Acceptance criteria

- [x] **QEMU.** With no display, the loader starts without a screen and `init` logs `compositor NOT STARTED: NO SCREEN` (`headless_board_check`, 27fef927c4: x32-2 and PCU, 2026-11-29).
  - No compositor runs, restarts or is quarantined.
  - The shell answers.
- [x] The groups with a screen pass as before, on both architectures (2026-11-29, through Effector: x86 "boot, display, shell, memory, clock" on x32, "the window manager" and "keys, shell, tools" on acc-1; aarch64 "boot and fault containment", "the board from a device tree, under U-Boot" and "RAM, ACPI and PCI above 4 GiB" on acc-2).
- [ ] **The Zero 3** (MOB): no compositor lines after `INIT READY`. Not claimed until seen.

## Related

- [100004-PRT-0019](../issues-done/100004-PRT-0019-the-status-led-blinks-with-the-tick.done) (the same message's other ask).
- [100000-PRT-0009](../issues-done/100000-PRT-0009-the-board-from-the-device-tree.done) (starting without a screen).
