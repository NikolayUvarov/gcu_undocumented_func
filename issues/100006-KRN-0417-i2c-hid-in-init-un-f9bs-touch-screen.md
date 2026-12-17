# 100006-KRN-0417 — `i2c_hid` in init: UN-F9B's touch screen, found in the ACPI tables

**Type:** `init`, `common/` · **Owner:** `KRN`; DRV may make it on its own branch under this number (delegated 2026-12-17) · **Priority:** P2 · **Status:** open · **Blocked by:** — (the machine's ACPI facts, DRV's second message) · **Roadmap:** H / [100006](100006-un-f9b-intel-n95-touch-pc.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

DRV's request of 2026-12-17 (`KRN/2026-12-17T0900Z-DRV-init-part-for-i2c-hid-un-f9b-touch.md` on `internal-dev-messages`), for 100006-DRV-0159.
- UN-F9B (Intel N95) has a Goodix `GDIX1002` touch screen: HID over I2C on an Intel LPSS I2C function (`8086:54E8` to `54EB`).
- DRV's ring-3 driver `i2c_hid` (`claude/100006-DRV-0159-un-f9b-touch`) owns one such function, polls it and sends the first contact as `pointer_absolute` through the input privilege.
- init does not start it, and nothing finds the function.

## Plan

1. **A boot image `i2c_hid`**, configurable, after `unred` and last before the shell: the next free handoff when it lands (main holds 52 on 2026-12-17; a request that lands first takes the next).
2. **Found in the tables, on x86 only.** The device whose `_HID` is `GDIX1002` in the DSDT or an SSDT; the `I2cSerialBusV2` in its `_CRS`, whose resource source names the controller; the controller's `_ADR`, the PCI function.
   - The scan is a bounded reading of the tables, as `init/src/hardware.rs` does for the battery (211-PRT-0008) and the transmit power (213-KRN-0122); no AML runs.
   - It lives in `libmind`, beside `mind::battery`'s, so that host tests read it.
3. **Grants**, only when that function is an LPSS I2C one (`8086:54E8`–`54EB`):
   - `SLOT_DEV0`: its BAR0 as `PLATFORM_DEVICE_BAR_IDLE` (registers only; no bus mastering, no DMA);
   - `SLOT_PRIV`: the input privilege.
4. **Arguments:** the function's index, then `addr=`, `hid=` and `fmcn=` where the tables give them as constants; none where the firmware fills them at run time (the driver then tries Goodix's two strap addresses).
5. **Later, not now:** the GPIO community page for the interrupt pad; the function's D0.

## Acceptance criteria

- **Host tests** (`libmind`): the scan finds the device, its address and the controller's `_ADR` in hand-made AML; truncated or malformed tables, a missing `_CRS` and a resource source naming no controller find nothing, without a panic. No machine's own tables enter the repository.
- **Host tests** (`boot_abi_host`, `services_host`): the image's place and grants.
- **QEMU x86:** with an SSDT given through `-acpitable` naming `GDIX1002` on a controller that is not there, init says so in the log and does not start `i2c_hid`; without it, nothing is said and nothing starts. aarch64 never starts it.
- **UN-F9B:** a touch moves the pointer (DRV's and MOB's run, recorded with the boot in 100006).

## Related

100006-DRV-0159, [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md) (`nvt_ts`, made the same way), [100006](100006-un-f9b-intel-n95-touch-pc.md).
