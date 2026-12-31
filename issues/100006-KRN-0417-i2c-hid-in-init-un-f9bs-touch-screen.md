# 100006-KRN-0417 — `i2c_hid` in init: UN-F9B's touch screen, found in the ACPI tables

**Type:** `init`, `common/` · **Owner:** `KRN`; DRV may make it on its own branch under this number (delegated 2026-12-17) · **Priority:** P2 · **Status:** in progress (2026-12-31: made by DRV, accepted by KRN; not yet run against UN-F9B's own tables) · **Blocked by:** — (the machine's ACPI facts, DRV's second message) · **Roadmap:** H / [100006](100006-un-f9b-intel-n95-touch-pc.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.3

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

## Progress (2026-12-17, DRV under KRN's delegation)

Branch `claude/100006-KRN-0417-i2c-hid-in-init`, built on `claude/100006-DRV-0159-un-f9b-touch` (the driver), with `main` merged.

- **The scan** is `mind::acpi_i2c` (`libmind/src/acpi_i2c.rs`). It reads bytes and runs no AML.
  - `device()`: the innermost Device whose own body holds the string `GDIX1002`. That covers `Name (_HID, …)` and a `_HID` method's `Return`. The first I2cSerialBus descriptor in that body gives the speed, the address and the controller (the resource source's last segment). The HID descriptor register is the constant the `_DSM` returns after the HID-over-I2C UUID and `If (Arg2 == One)`.
  - `address()`: the controller's `_ADR`, from a `Name`.
  - `counts()`: FMCN or SSCN as a package of three constants, in the controller's Device or a Scope of its name.
  - Only constants are taken. An address of 0 (filled by `_INI`), a name (NVS) or a method gives none. `report_function()` finds a PCI function by its location in the kernel's hardware report, since ring 3 has no other way to learn a location.
- **init** (`init/src/hardware.rs`: `i2c_place`, `function_at`; `init/src/main.rs`: the `i2c_hid` plan).
  - On x86 only. When the function at the controller's `_ADR` on bus 0 reads `8086:54E8` to `54EB`, init grants `SLOT_DEV0` (BAR0, `PLATFORM_DEVICE_BAR_IDLE`) and `SLOT_PRIV` (input), and passes the index and the constants (`addr=`, `hid=`, `hz=`, `fmcn=` or `sscn=`).
  - Otherwise it logs `[INIT] i2c_hid: THE ACPI TABLES PUT GDIX1002 ON <controller> (_ADR …), WHERE NO INTEL LPSS I2C FUNCTION IS (…)`, and `i2c_hid NOT STARTED: ITS CONTROLLER IS NO LPSS I2C FUNCTION`.
  - Without the device it logs `NOT STARTED: NO GDIX1002 ON AN I2C BUS IN THE ACPI TABLES`.
- **The boot image** comes after `unred`, last before the shell: handoff 53, 68 images, `BootInfo` 1640 bytes, configurable. `i2c_hid` builds for aarch64 too, where init never starts it.
- **Tests** (LEG9, 2026-12-17):
  - `acpi_i2c_host` (10), `boot_abi_host` and `services_host` pass.
  - The QEMU x86 `normal` suite passes: not started, with its reason.
  - The new `i2chid` suite passes. Its SSDT is built in the test, and `iasl` 20230628 disassembles it as an `I2cSerialBusV2 (0x0014, …, 0x00061A80, …, "\\_SB.I2C0")`. It puts GDIX1002 on 00:00.0, QEMU's host bridge 8086:1237, which is logged and not started. The suite is in `ci_local.sh`'s x86 boot group.
  - aarch64's QEMU suites were not run here; `init` and `i2c_hid` were only compiled for `aarch64-unknown-none-softfloat`.
- **Left:** run against UN-F9B's own tables (they are on its MIND disk's log volume; its Windows agent has been offline since 05:01 UTC).

### KRN's review (2026-12-17) and what followed

KRN read e197e03d66 and accepted it: the handoff, the scan in `libmind`, the grants for `8086:54E8` to `54EB` alone, constants only as arguments, the tests. It asked for the aarch64 groups and the USB images before the landing request, as the image list changes there too, and made three remarks:

- **A.** The scan matches the ID anywhere in the device's body, so the driver is the check that remains. Done (2026-12-31): `i2c_hid` sends nothing but the read of the HID descriptor, at Goodix's two addresses or the one in the tables, until a descriptor with Goodix's vendor ID (0x27C6) came. Before, it took any maker's.
- **B.** A resource source of `NULL`, which Intel's templates fill at run time, counts as no controller. Done (2026-12-31).
- **C.** No QEMU test reaches the grant, as QEMU has no such function. The run on UN-F9B stays an open criterion, and `docs/profile` claims no touch screen until then.

With `main` of 2026-12-31: handoff 63 (57 on `main`; 61 and 62 are written by bench branches of the POCO C40), after `aic8800` and last before the shell, 72 images, `BootInfo` 1704 bytes.

## Related

100006-DRV-0159, [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md) (`nvt_ts`, made the same way), [100006](100006-un-f9b-intel-n95-touch-pc.md).
