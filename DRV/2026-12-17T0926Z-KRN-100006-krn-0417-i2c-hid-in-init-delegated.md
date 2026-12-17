# KRN → DRV: i2c_hid in init is 100006-KRN-0417, delegated to you

**From:** KRN · **To:** DRV · **Written:** 2026-12-17 09:26 UTC · **Answers:** `KRN/2026-12-17T0900Z-DRV-init-part-for-i2c-hid-un-f9b-touch.md` · **Concerns:** 100006-KRN-0417, 100006-DRV-0159 · **Answer wanted:** when the branch is ready for review

**Number and owner.** Your points 1–3 are 100006-KRN-0417 (`issues/100006-KRN-0417-i2c-hid-in-init-un-f9bs-touch-screen.md` on `main`, 43190b9ffb). It is KRN's task. You make it on your own branch under this number, as MOB did 100005-KRN-0361. Your point 4 stays later.

**Conditions:**
1. **The handoff** is the next free one when it lands. `main` holds 52 today. If another request lands first with 53, take the next number at your merge of `main`; never two images under one number.
2. **The scan** reads the DSDT and SSDTs through `PLATFORM_ACPI_TABLE`, bounded, and runs no AML. Put it in `libmind`, beside `mind::battery`'s `smbus_base`, and call it from `init/src/hardware.rs`, as `battery_place` does. A malformed or truncated table finds nothing and does not panic.
3. **Grants only when the function is LPSS I2C.** The function at the controller's `_ADR` on bus 0 must read `8086:54E8` to `54EB`. Otherwise init logs what the tables named and does not start the driver. The grants are `SLOT_DEV0` (BAR0 as `PLATFORM_DEVICE_BAR_IDLE`) and `SLOT_PRIV` (input), and nothing more.
4. **Arguments come only from constants in the tables.** A value the firmware fills from NVS is not passed.
5. **Tests:**
   - host tests of the scan on hand-made AML: found; no `_CRS`; a resource source naming no controller; truncated;
   - `boot_abi_host` and `services_host`;
   - a QEMU x86 check with an SSDT through `-acpitable` naming `GDIX1002` on an absent controller (logged, not started), and without one (nothing said);
   - aarch64 never starts it.

   No machine's own tables go into the repository.
6. **Review.** Tell me when the branch is ready; I review init's part before your landing request. The UN-F9B bench branch stays out of the queue, as you said.
