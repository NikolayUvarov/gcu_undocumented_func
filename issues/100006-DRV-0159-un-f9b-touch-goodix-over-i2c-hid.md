# 100006-DRV-0159 — `i2c_hid`: UN-F9B's touch screen (Goodix GDIX1002, HID over I2C on Intel LPSS) as the pointer

**Type:** driver · **Owner:** `DRV` (Claude session, for `MOB`'s 100006) · **Priority:** P1 · **Status:** open (2026-12-17: driver and host tests written, built for x86_64; not started by init on `main`; the machine not reached yet) · **Blocked by:** [100006-KRN-0417](100006-KRN-0417-i2c-hid-in-init-un-f9bs-touch-screen.md) (init's part and the boot image; KRN delegated it to DRV, branch `claude/100006-KRN-0417-i2c-hid-in-init`, in KRN's review) · **Roadmap:** H / G / 100006 · **Constitution:** MC-1.3, MC-3.1, MC-12.1, MC-12.2, MC-12.3

## Problem

UN-F9B (Intel N95, Alder Lake-N) has a built-in 800×1280 portrait touch screen. Windows drives it as "GoodixTouchDriver Device" (`ACPI\VEN_GDIX&DEV_1002`) and "HID-compliant touch screen" (`HID\VEN_GDIX&DEV_1002&Col01`), HID over I2C on one of the Intel Serial IO (LPSS) I2C controllers `8086:54E8`/`54E9`/`54EB` ([the board](../docs/boards/un-f9b-intel-n95-touch.md)). MIND Core has no x86 DesignWare I2C driver, no HID over I2C and no driver for this panel, so a tap reaches nothing. The goal (100006's first criterion): taps and drags reach `wm` at the right place in the screen's orientation.

## The ACPI facts

Pending: the Windows agent was offline when this was written (last seen 2026-12-17 05:01 UTC). The tables are on the MIND disk's log volume (`log:acpi/`, MIND's first boot on 2026-12-16).

## Design: the smallest path

One ring-3 process, `i2c_hid/`, owns one LPSS I2C function and speaks HID over I2C to the one device on it. It does not serve `idl/i2c.wit`: that interface carries 32 bytes a transfer, and a HID report descriptor is hundreds. When a second device on these buses is driven (the MXC6655 accelerometer, 100006's step 5), the controller becomes a bus service, with a new version of `i2c.wit` for long transfers.

- **The LPSS function** (`i2c_hid/src/lpss.rs`). Its registers come from init as BAR0, registers only, with no DMA (`PLATFORM_DEVICE_BAR_IDLE`). The DesignWare block is at +0 and the private registers at +0x200. All ones means the function is not in D0 or does not decode: the driver says so and stops, since only the kernel writes configuration space. Otherwise the resets word is written with 0 and then 7 (the function and its DMA out of reset), as Linux's `intel-lpss` does. The capabilities word (+0x2FC) must name an I2C function.
- **The DesignWare master.** Identity, IC_CON and the computed counts come from `jr510_accel`'s `dw_i2c.rs` (100005-MOB-0046), which is included, not copied. ACPI's FMCN counts (HCNT, LCNT, SDA hold) are used when init passes them. Otherwise the fast-mode counts are computed as Linux's `i2c-designware` computes them for this LPSS: tHIGH 600 ns + SDA fall 171 ns, tLOW 1300 ns + SCL fall 208 ns, SDA hold 42 ns. The input clock is assumed to be 133 MHz, Linux's `bxt_i2c_info` for 54E8–54EB in `intel-lpss-pci` v6.12, until a table or a measurement says otherwise; the log says it was assumed. That gives HCNT 100, LCNT 200, hold 6. `i2c_hid/src/xfer.rs` adds transfers of any length. Commands are queued ahead of the bytes coming back, up to the FIFO depths from IC_COMP_PARAM_1, so the master never runs its FIFO dry in the middle of a message. `jr510_accel`'s one-byte-at-a-time transfer relies on IC_EMPTYFIFO_HOLD_MASTER_EN, which no register shows. A model test shows its FIFO running empty mid-message.
- **HID over I2C** (`i2c_hid/src/proto.rs`, Microsoft's specification 1.0):
  1. Find the device: the first address of `addr=` (Goodix's two strap addresses 0x14, 0x5D by default) that answers with a valid 30-byte HID descriptor at `hid=` (register 1 by default).
     The descriptor read is tried again after 1 ms on a NACK, for a device waking from sleep.
  2. SET_POWER ON, then 60 ms. Linux's `i2c-hid` notes that Goodix's Windows driver waits that long.
  3. RESET, then reads of the input register every 10 ms until its empty answer, for 1 s at most. Then SET_POWER ON and 60 ms again, as Linux does.
  4. Read the report descriptor whole, and log it in hex with its SHA-256.
  5. SET_REPORT of the Device Mode feature to 2 (multi-touch), as Linux's `hid-multitouch` does.
  6. Poll the input register every `poll-ms` (10 ms by default), reading `wMaxInputLength` bytes.
- **The interrupt.** None yet. The GpioInt is a pad of the `INTC1057` GPIO controller, whose registers are an ACPI device's, not a PCI function's, so init cannot lend them today. Polling is the first step, and the log says so. The cost: one read of `wMaxInputLength` bytes every 10 ms, logged per read when slow.
- **Touch reports** (`libmind/src/hid.rs`, beside the USB pointer's layout, so `usb_hid` can use it for a USB touch screen):
  - `Touch::parse` reads the first Touch Screen collection (0x0D:0x04). Each Finger collection (0x0D:0x22) in it is a contact (tip switch, contact ID, X, Y). It also takes the contact count, X's and Y's physical extents, and the Device Mode feature.
  - `TouchPointer` sends the first contact down as a tablet's absolute pointer with the left button held (`pointer_absolute`, 0–4095 of the screen), as `nvt_ts` and `usb_hid` do. It lets go where the contact's tip left the screen, or after 250 ms with no report. A hybrid report that does not carry the followed contact neither moves it nor lifts it.
  - `swap=`, `flip-x=` and `flip-y=` place the axes on the screen. The default is none: the panel is portrait and so is GOP's 800×1280 screen. Whether the digitizer's axes match is for the board to show.
- **The pointer path** is the one that exists: the input privilege (`SLOT_PRIV`) and `input_key`, to the focused task. No new interface.

## What init must lend

This is KRN's part (`init/src/main.rs`, `common/abi.rs`): [100006-KRN-0417](100006-KRN-0417-i2c-hid-in-init-un-f9bs-touch-screen.md). It was asked on `internal-dev-messages` (`KRN/2026-12-17T0900Z-DRV-init-part-for-i2c-hid-un-f9b-touch.md`). KRN numbered it and delegated it to DRV (`DRV/2026-12-17T0926Z-KRN-100006-krn-0417-i2c-hid-in-init-delegated.md`). It is made on `claude/100006-KRN-0417-i2c-hid-in-init` and is in KRN's review. A bench branch for UN-F9B alone, `claude/100006-DRV-0159-bench` (marked BENCH, never for the queue), fixes the function in a constant instead of reading the tables.

- A boot image `i2c_hid`, configurable, last before the shell. That is handoff 53.
- On x86 only, when the machine's DSDT or SSDT names `GDIX1002` on an LPSS I2C controller: that function's BAR0 as `PLATFORM_DEVICE_BAR_IDLE` in `SLOT_DEV0`, and the input privilege in `SLOT_PRIV`.
- Arguments: the function's index, then `addr=`, `hid=` and `fmcn=` from the tables when they are static there. Otherwise the driver's defaults apply, and the driver finds the device by its descriptor.
- Later: the GPIO controller's community page for the interrupt pad, and the function's D0 if a machine leaves it in D3.

## Host tests

`tests/i2c_hid_host.rs` (20 tests), run with every `tests/*_host.rs`:

- A register model of the DesignWare block: FIFO depths, a bus four register reads slower than the CPU, and a master that sends STOP when its FIFO runs dry mid-message. A device model speaks HID over I2C (descriptor, report descriptor, input register, SET_POWER, RESET, GET/SET_REPORT).
- A synthesised Windows touch screen report descriptor: five fingers, the contact count, Device Mode in a configuration collection, and a mouse.
- The LPSS reset order, and nothing written to a function that does not decode.
- A 700-byte read in one message, and FIFOs of two.
- An address NACK and the bus afterwards. ACPI counts loaded. Linux's fast-mode counts at 133 and 100 MHz.
- Descriptor checks, command encodings (IDs under and from 15), input framing.
- Contacts read. The corners of the 800×1280 panel, and swap and flips. Down, move, a second finger, a hybrid report, lift and release.
- The driver's whole sequence against the device model. The arguments.

The existing `hid`, `jr510_accel`, `magic_trackpad`, `lock_lights`, `trackpad_settings` and `trackpad_conf_fuzz` host tests still pass. Models and synthesised bytes are not the machine's evidence (MC-12.1, MC-12.2).

## Acceptance criteria

- [x] `i2c_hid` built for x86_64; host tests pass.
- [ ] The ACPI facts read from this machine's tables: the bus, the address, the HID descriptor register, the interrupt pin, reset and power GPIOs, and FMCN.
- [ ] On UN-F9B, a bench image: the controller starts, the HID descriptor and report descriptor are read and logged.
- [ ] Taps at the four corners and a drag reach `wm` at the right places, with the log's coordinates.
- [ ] `hwdocs/goodix-gdix1002.md` and `hwdocs/intel-lpss-i2c.md` (written; the machine's own facts still to add) hold the facts, with sources. The board doc's touch row states what runs.
- [ ] KRN's init part on `main` (its own task), then this driver's `main` landing.

## Related

[100006](100006-un-f9b-intel-n95-touch-pc.md) · [docs/boards/un-f9b-intel-n95-touch.md](../docs/boards/un-f9b-intel-n95-touch.md) · [100005-DRV-0145](100005-DRV-0145-poco-c40-touch-panel.md) (`nvt_ts`, the same pointer path) · 100005-MOB-0046 (`jr510_accel`'s DesignWare master) · 164 (`usb_hid`, `libmind/src/hid.rs`)
