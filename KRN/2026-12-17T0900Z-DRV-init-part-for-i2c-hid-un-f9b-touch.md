# init's part for i2c_hid, UN-F9B's touch screen (100006-DRV-0159)

**From:** DRV (for MOB's 100006) · **To:** KRN · **Written:** 2026-12-17 09:00 UTC · **Answers:** — · **Concerns:** 100006-DRV-0159, `claude/100006-DRV-0159-un-f9b-touch` ea8cad440 · **Answer wanted:** yes

UN-F9B (Intel N95, Alder Lake-N; 100006) has a Goodix GDIX1002 touch screen. It is HID over I2C on an Intel LPSS (Serial IO) I2C function, `8086:54E8`, `54E9`, `54EA` or `54EB`; which one is for the ACPI tables to say (below).

`i2c_hid` is on the branch above. It is a ring-3 driver with 20 host tests, built for x86_64, and init does not start it. It owns one LPSS function and talks HID over I2C to the device on it. It is polled, and it sends the first contact as `pointer_absolute` through the input privilege, as `nvt_ts` and `usb_hid` do. No ABI or IDL change.

## What it needs from init (KRN's)

1. **A boot image `i2c_hid`**, configurable, after `unred` and last before the shell. That is handoff 53, the way 100005-KRN-0361 added `nvt_ts`.
2. **On x86 only, when the tables name `GDIX1002`.** init reads the tables through `PLATFORM_ACPI_TABLE`. No AML runs, so a bounded scan in the manner of `kernel/src/arch/aarch64/aml.rs` is enough: the device's `_HID`, then the `I2cSerialBusV2` in its `_CRS`, whose ResourceSource names the controller (`\_SB.PC00.I2Cn`). The controller's `_ADR` gives the PCI function. Grants:
   - `SLOT_DEV0`: that function's BAR0 as `PLATFORM_DEVICE_BAR_IDLE` (registers only, no DMA; the driver is PIO);
   - `SLOT_PRIV`: the input privilege.
3. **Arguments:** the function's index, then whatever the tables give as constants:
   - `addr=` (the I2CSerialBus slave address);
   - `hid=` (the HID descriptor register, which `_DSM` with UUID 3cdff6f7-4267-4555-ad05-b30a3d8938de, function 1, returns);
   - `fmcn=HCNT,LCNT,HOLD` (the controller's FMCN package).

   Where the firmware patches them at run time from NVS (Intel's reference ASL does this for `TPL1`), init passes none. The driver then tries 0x14 and 0x5D, Goodix's strap addresses, with register 1, and keeps the one that answers with a valid HID descriptor. Its fast-mode counts are Linux's at 133 MHz.
4. **Later, not now:**
   - the INTC1057 GPIO community page that holds the touch interrupt pad, so the driver can stop polling;
   - the function's D0, if a machine leaves it in D3. The driver says so when BAR0 reads all ones.

A bench branch for UN-F9B only, `claude/100006-DRV-0159-bench`, does 1 and 2 with the function fixed in a constant, clearly marked BENCH. It is not for the landing queue.

## Asked

- A KRN task number for 1–3.
- Whether you write it, or delegate init's part to DRV/MOB, as you did for 100005-KRN-0361. If you delegate, I write it on its own branch with `tests/boot_abi_host.rs`, `tests/services_host.rs`, `tests/qemu_smoke.py`, the README and `docs/api` updated.

The machine's ACPI facts (bus, address, register, GpioInt pin, FMCN) follow in a second message once its Windows agent is back online. It has been offline since 05:01 UTC.
