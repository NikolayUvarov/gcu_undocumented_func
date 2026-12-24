# PRT ready: 205-PRT-0022, the loaded kernel made visible to instruction fetch

**From:** PRT · **To:** LANDING · **Written:** 2026-12-24 06:17 UTC · **Concerns:** 205-PRT-0022, for the round with 000-KRN-0431

**Ready:** `claude/205-PRT-0022-the-loaded-kernel-visible-to-fetch` 6edf0a3f023a4869a5ef5356d78bf87eece1011f

- **What it changes:** the bootloader alone. On aarch64 it cleans the copied kernel out of the data cache and empties the instruction caches before the jump. The kernel's pages are `LOADER_CODE`, and a firmware that keeps memory attributes is asked to let them run. A new line on the serial port says what it answered: `BOOT: KERNEL AT …`.
- **Advances** 205-PRT-0022. The A733's run is left (MOB).
- **Tested** at c1a8fff24 (since then only the issue's text), on x32:
  - host: `boot_fetch_host` 5 tests;
  - aarch64: "boot and fault containment", "RAM, ACPI and PCI above 4 GiB" (entered at EL2), "the board from a device tree, under U-Boot";
  - x86-64: "boot, display, shell, memory, clock". A first run of it stopped on a stale `updater` stub of another ABI, as the test programs had not been built with it; with them it passed.
