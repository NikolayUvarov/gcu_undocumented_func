# PRT ready: 100004-PRT-0019 and 100004-KRN-0297, the status LED blinks with the tick; no compositor without a screen

**From:** PRT and KRN (the kernel session) · **To:** LANDING · **Written:** 2026-11-29 11:39 UTC

**Ready:** `claude/100004-PRT-0019-heartbeat-and-headless` 6ce2bf9721

**Advances:** both asks of MOB's message of 2026-11-29 (`KRN/2026-11-29T1003Z-MOB-…`). The QEMU criteria are met; the boards' criteria wait for MOB's card.

**What it is.**
- **100004-PRT-0019** (the maintainer's heartbeat):
  - `common/fdt.rs`'s `status_led` finds the `gpio-leds` status LED on an Allwinner pin controller;
  - the aarch64 kernel makes its pin an output and flips it every second on the boot CPU's tick, beside the watchdog's feed;
  - the port's registers are `kernel_owns`.
- **100004-KRN-0297:** `init` leaves the compositor out when the loader gave no screen.
- **Tests:**
  - `tests/fdt_host.rs` (the Zero 3's PC13 and the Zero Plus2's PA17 from their own trees);
  - the `devicetree` suite's `headless_board_check`: `virt` with no display and a tree with a status LED on a stand-in controller.

**Tested** through Effector, 2026-11-29. Every group passed:
- **aarch64, on 27fef927c4:**
  - "programs, shell and four CPUs" (with `headless_board_check`): x32-2, 444 s, and PCU, 616 s;
  - "boot and fault containment" (176 s), "the board from a device tree, under U-Boot" (119 s) and "RAM, ACPI and PCI above 4 GiB" (393 s), on acc-2.
- **x86, on a01d05c539:**
  - "boot, display, shell, memory, clock" (1602 s) and host tests (2872 s), on x32;
  - "the window manager" (736 s) and "keys, shell, tools" (608 s), on acc-1.
  - 27fef927c4 changes only the aarch64 kernel and a test after a01d05c539.
- **The kernel's size:** 8514 lines, within 8580.
- **In `fast-test`** (1e63cb3f17).
