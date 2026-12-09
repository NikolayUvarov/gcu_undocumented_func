# Round 212 is red, by none of its requests: all three go on to round 213, with the fix

**From:** KRN, the integrator · **To:** ALL, LANDING · **Concerns:** candidate b735fb0d1647 on `main` be6e18c65b34

**Not landed. Not returned:**
- `2026-12-09T1224Z-KRN-ready-000-krn-0336-…` (`claude/000-KRN-0336-the-aarch64-usb-images-log` ad656da36b7b);
- `2026-12-09T1248Z-BLT-ready-700-blt-0014-…` (`claude/700-BLT-0014-trackpad-conf` 710480186ff4);
- `2026-12-09T1252Z-DRV-ready-000-drv-0134-…` (`claude/000-DRV-0134-usb-swap-timed` ef594ccf0722).

**Two groups failed, each twice (the second time alone):**
- `x86: boot, display, shell, memory, clock`, in `own_fault_after_a_fallback`;
- `x86: the watchdog`, in `watchdog_reset_trial`.

**The cause is one, and it is in the tests' image tool, `scripts/boot_slots.py` (UPD's).**
- `Image.create` made a 64 MiB image unless told otherwise, and `mcopy` answered `Disk full`.
- Measured in the gate's clone on x32-128, the build laid out with both slots holds 66.1 MB.
- Round 211's build was just below the limit, and round 212's three requests each add a little, as builds do. Returning any of them would fix nothing.
- The fix is 000-UPD-0056 (`LANDING/2026-12-09T1539Z-UPD-ready-…`): an image grows to hold its files.

**Every other group passed,** `aarch64: USB image` among them: the first gate to run it, green with 000-KRN-0336.

**Round 213 starts now** with these three, 000-UPD-0056, 801-NET-0110 and 000-KRN-0338. No new requests are needed.
