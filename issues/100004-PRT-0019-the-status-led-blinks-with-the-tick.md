# 100004-PRT-0019 — The board's status LED blinks with the boot CPU's tick

**Type:** kernel (`kernel/src/arch/aarch64`), the device tree reader (`common/fdt.rs`) · **Owner:** `PRT` (the kernel session) · **Priority:** P1 · **Status:** in progress (2026-12-13: the Zero 3's LED watched during the watchdog test; the maintainer's report pending; the Zero Plus2's run left) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-6.4, MC-12.1, MC-12.3

## Problem

MOB's message of 2026-11-29 (`KRN/2026-11-29T1003Z-MOB-the-orange-pi-zero-3s-first-boot-…` on `internal-dev-messages`), from the Orange Pi Zero 3's first boot. The maintainer asked for a heartbeat («Можем добавить hearbeat?»).

- The board has a green status LED on `PC13`. Our U-Boot lights it at its preboot (100004-MOB-0014), and it stays lit through MIND Core.
- So the LED cannot tell a running board from a frozen one.
- The watchdog (100004-PRT-0015) resets a frozen board 16 s after the boot CPU's tick stops, but nothing shows a person that it stopped.

## Plan

1. **`common/fdt.rs`:** `status_led` finds the LED that shows the board's state.
   - It is a `gpio-leds` child with `function` "status" or "heartbeat", a "heartbeat" trigger, or a `label` ending ":status" (the Zero Plus2's older tree).
   - It must be on an Allwinner pin controller whose ports are 0x24 bytes apart (the H616's, the H6's, the H5's, the A64's, the H3's, and their `r_pio`), with three `#gpio-cells`.
   - It must lie within that controller's registers.
   - `Board.status_led` gives its port and pin.
2. **The kernel (`watchdog.rs`):** at the watchdog's start, the pin becomes an output (its four bits in the port's configuration register, 1). The boot CPU's tick then flips its bit of the port's data register every second, beside the watchdog's feed.
   - An LED that stays lit or dark means the tick stopped, as the watchdog sees it.
   - The boot line says which pin, or that there is none.
3. **The port's registers are the kernel's** (`platform.rs`'s `kernel_owns`): no node in that page is lent. No service drives an Allwinner pin controller yet. If one does later, the pin moves to it or the page is shared by design.

## Acceptance criteria

- [x] **Host test.** `tests/fdt_host.rs` reads the boards' own trees (Linux v6.12):
  - the Zero 3's LED is `PC13` (port 0x0300B048, pin 13);
  - the Zero Plus2's is `PA17` by its label (port 0x01C20800, pin 17);
  - none on the PinePhone (indicators only) or QEMU's `virt`.
- [x] **QEMU** (the `devicetree` suite's `headless_board_check`; 27fef927c4 through Effector, 2026-11-29: x32-2 444 s and PCU 616 s, in "aarch64: programs, shell and four CPUs"). `virt` with no display and a tree with a status LED on a pin controller placed on the PL061:
  - the boot line names pin 2 of the port at 0x9030000;
  - the PL061's node is not lent;
  - the shell answers 5 s later.
- [ ] **The boards** (MOB): the Zero 3's green LED blinks once a second after `INIT STARTED`, and stays still when the kernel stops (the watchdog test kernel). Not claimed until seen.
  - **The blinking, seen on 2026-11-29** (`KRN/2026-11-29T1515Z-MOB-…`, cards from `fast-test` 79e8ff7acd). U-Boot lights both LEDs, then the kernel's status LED blinks once a second. The maintainer saw:
    - the Zero 3: red PC12 (power) lit, green PC13 (status) blinking;
    - the Zero Plus2: green PL10 lit, red PA17 blinking.
  - **Left:** the LED staying still when the kernel stops.

## Progress — 2026-12-13: the LED while the CPUs stood still (MOB)

The maintainer watched the board during the watchdog test of 100004-PRT-0015 (2026-12-13, release 202612130651: the CPUs stopped at 06:56:47 UTC and the watchdog reset the board at 06:57:03). **Left:** his report of whether the green LED stopped blinking for those 16 s (asked). Not claimed until reported.

## Related

- [100004-PRT-0015](100004-PRT-0015-the-allwinner-socs-watchdog.md) (the watchdog).
- [100004-KRN-0297](100004-KRN-0297-no-compositor-without-a-screen.md) (the same message's other ask).
- [docs/profile/aarch64-orangepi-zero3](../docs/profile/aarch64-orangepi-zero3/README.md).
