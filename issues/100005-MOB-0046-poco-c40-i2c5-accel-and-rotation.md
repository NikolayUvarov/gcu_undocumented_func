# 100005-MOB-0046 — POCO C40 accelerometer over DesignWare I2C5 and auto-rotation

**Type:** driver, platform · **Owner:** `MOB` · **Priority:** P1 · **Status:** in progress (2026-12-16, SC7A20 and automatic rotation exercised on the presentation handset) · **Blocked by:** 100005-KRN-0385 and the menu lock in 100005-APP-0199 · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-2.4, MC-3.1, MC-12.1, MC-12.2, MC-12.3, MC-12.4

## Problem

Stage 3 of the maintainer's order for the POCO C40 (Xiaomi `frost`, JLQ JR510) is automatic screen rotation from the phone's orientation sensor.

From the stock MIUI V13.0.17.0.RGFRUXM images (`vendor_boot.img`, `dtbo.img` overlay 06, `vendor_boot` ramdisk `jlq-gpio.ko`, and `dsp.bin`'s `sshub.bin` disassembly):
- Android drives the sensors through a Cortex-M4 sensor hub (`jlq,nanohub`) loading proprietary `sshub.bin` at `0x3303c000`.
- The sensor hub's I2C bus 0 is **DesignWare I2C5 at `0x34100000`** (`i2cMasterRequest` in `sshub.bin`, VA `0x33046430`), in the same `0x3410xxxx` CM4 peripheral block as `ssi1` (`0x34102000`, already driven from the AP by MIND's `nvt_ts`, 100005-MOB-0043).
- `sshub.bin` supports two second-source 3-axis accelerometers on I2C5 (no gyroscope and no magnetometer exist on this phone):
  - **Silan SC7A20** (LIS3DH-compatible) at 7-bit address **`0x18`**, `WHO_AM_I` reg `0x0F` = **`0x11`**, 12-bit left-justified XYZ at `0x28..0x2D` (auto-increment `0xA8`);
  - **MiraMEMS DA215S** at 7-bit address **`0x27`**, `CHIP_ID` reg `0x01` = **`0x13`**, soft reset `0x24` to reg `0x00`, 14-bit left-justified XYZ at `0x02..0x07`.
- Clock and pin registers (from stock `vendor_boot` DTB and `jlq-gpio.ko`):
  - `TOP_CRG` (`0x34511000`) `+0x120`: `i2c5_ic_clk_srcmux` bits 2:1 (write-enable 18:17; `0` = 3.2 MHz, `1` = 19.2 MHz, `2` = `pll_comm_12d` 66.67 MHz), `i2c5_ic_clk_src` gate bit 0 (write-enable 16);
  - `CM4_SYSCTRL` (`0x34103000`) `+0x00C`: bit 5 (`0x20`) = `i2c5_pclk`, bit 6 (`0x40`) = `i2c5_ic_clk` (matching `sshub.bin` VA `0x33046214` setting `0x60` at `0x3410300c`);
  - `PINCTRL` (`0x34501000`): pin **22** (`+0x058`, `I2C5SCL`) and pin **23** (`+0x05C`, `I2C5SDA`), function `i2c5` = mux `0`, pull-up `1 << 8` (`0x100`).

Using **path B** (driving DesignWare I2C5 directly from the AP without loading `sshub.bin`) avoids any proprietary firmware blob (AGENTS.md section 3) and needs only one 4 KiB MMIO page (`0x34100000`) lent to the ring-3 driver (MC-3.1), following the `nvt_ts` pattern where U-Boot opens the clocks and pinmux and marks the node `"okay"` only if read-back holds.

## Plan

1. **Read-only U-Boot probe on the phone** (under `phone.lock`, Wi-Fi keeps priority):
   - Inspect top mailbox `GEN_REG0..7` (`0x34500150..0x3450016C`), `sshub` load window (`0x3303c000`), `TOP_CRG+0x120` (`0x34511120`), `CM4_SYSCTRL+0x00C` (`0x3410300C`), and pinctrl pins 22/23 (`0x34501058..0x3450105C`).
   - Check DW I2C5 `IC_COMP_TYPE` (`0x341000FC`, expect `0x44570140`) once clocks are open, confirm the AP can access I2C5 without CM4 hub interference, and probe `0x18` (SC7A20 `0x0F`) and `0x27` (DA215S `0x01`) plus read raw XYZ to identify the fitted chip and board axis mapping.
   - Add `tools/jr510_uboot/probe-accel.sh` (scripted `uboot-session.sh` probe requiring no `boot_a` reflash) and `tools/jr510_uboot/files/board/jlq/jr510/mind_accel.c` (clean U-Boot setup/probe command parallel to `mind_touch.c`, for when U-Boot is next rebuilt).
2. **Host-tested ring-3 driver crate `jr510_accel/`** (`#![no_std]`, polled at 10 Hz, zero proprietary files):
   - `src/dw_i2c.rs`: Synopsys DesignWare APB I2C master driver (version/comp-type check `0x44570140`, SCL timing calculation for standard 100 kHz and fast 400 kHz modes matching `sshub.bin`'s 66.67 MHz timing, clean disable/enable polling, combined write-then-read with repeated START, explicit `TX_ABRT_SOURCE` decoding into `AddressNack` / `DataNack` / `ArbitrationLost`, timeout recovery).
   - `src/chip.rs`: SC7A20 (`0x18`, WHO_AM_I `0x11`, 12-bit left-justified XYZ, BDU+HR ±4g) and DA215S (`0x27`, CHIP_ID `0x13`, soft reset, 14-bit left-justified XYZ, ±8g) auto-detection, initialization, and milli-g readout, plus configurable 3×3 axis-orientation mount matrix.
   - `src/orient.rs`: Integer-only gravity-based orientation classifier (`Portrait0`, `Landscape90`, `Portrait180`, `Landscape270`) with tilt-angle deadzone (flat-on-table hold), angular hysteresis band, debounce settle count, rotation lock switch, and manual override support (matching the Power-menu manual override + lock design).
   - `src/args.rs` and `src/main.rs`: Ring-3 entry point taking `SLOT_DEV0` (the single 4 KiB I2C5 page), `clock=`, `bus-hz=`, `poll-ms=`, `mount=`, `lock=` arguments, logging detected chip, initial sample, and every orientation change (ready to emit events once KRN's orientation sink lands).
3. **Host tests (`tests/jr510_accel_host.rs`)**:
   - Register-level DesignWare I2C controller model (`IC_CON`, `IC_TAR`, `IC_DATA_CMD` cmd/stop/restart bits, TX/RX FIFOs, `IC_ENABLE_STATUS`, `IC_TX_ABRT_SOURCE`, unclocked zero-readback fault, stall/timeout fault).
   - Register-level SC7A20 and DA215S I2C slave models (WAI/CHIP_ID, init registers, auto-increment vs non-auto-increment readout, negative/positive 12-bit and 14-bit two's-complement conversion, NACK on absent chip).
   - Full orientation classifier test suite (all 4 orientations, hysteresis around 45° boundaries, flat-on-table Z-dominant hold, free-fall / shock magnitude rejection, debounce filtering, rotation lock freezing auto changes while permitting manual override, mount matrix transforms).
4. **Cross-track coordination (APP & KRN)**:
   - Follow up on the 2026-12-13 17:02 UTC rotation/safe-area messages in `APP/` and `KRN/` and record explicit requests in `issues/requests-KRN.md` and `issues/requests-APP.md`:
     - **KRN**: exact-tuple JR510 node binding for `snps,designware-i2c` at `0x34100000` (1 page, `SLOT_DEV0` only, no IRQ/DMA, never sharing eMMC page `0x34458000`); orientation event sink / `display.wit` rotation version; boot image entry for `jr510_accel.elf`.
     - **APP**: rotation lock toggle (`auto` / `locked`) alongside portrait/landscape manual override in the `KEY_MENU` Power-key menu, plus corner-safe-area insets for `wm`.

## Slot contract on the automatic rotation bench

- **Node:** `i2c@34100000`, `compatible = "jlq,jr510-i2c5"`, `clock-frequency = <66666667>`, `reg = <0 0x34100000 0 0x1000>`, `status = "okay"` (marked `"okay"` by U-Boot `mind_accel` only after `TOP_CRG+0x120`, `CM4_SYSCTRL+0x00C` bits 5–6, and pinctrl pins 22–23 read back and `IC_COMP_TYPE == 0x44570140`).
- **Grants:** `SLOT_DEV0 = PLATFORM_MMIO(i2c5, 0)` (4 KiB at `0x34100000`); no IRQ, no DMA, no GPIO/pinctrl/CRG/mailbox pages; a client with `BADGE_ORIENTATION` in `SLOT_DISPLAY` for the compositor’s `sensed` call.
- **Arguments:** `snps,designware-i2c clock=66666667 bus-hz=400000 poll-ms=100 allow180=on`.

## Acceptance criteria

- [x] Read-only U-Boot probe executed on the POCO C40 under `phone.lock` with build/run ID recorded (MC-12.1): mailbox regs, `0x3303c000`, clock/pinmux state, `IC_COMP_TYPE`, and fitted accelerometer ID (`0x18` SC7A20 `WHO_AM_I = 0x11`, `0x27` DA215S NACK) observed in run `20261213T181952Z-accel-probe` (raw XYZ axis sign verification on phone remains once driver runs on phone).
- [x] `jr510_accel/` crate (`no_std`, compiles cleanly for `aarch64-unknown-none-softfloat` and `x86_64-unknown-none`): DW I2C master, SC7A20 + DA215S drivers, gravity orientation classifier with hysteresis, flat hold, debounce, and rotation lock.
- [x] `tests/jr510_accel_host.rs` passes under `scripts/host_tests.sh` covering DW I2C register model, both chip models, NACK/timeout error paths, and orientation state machine (host tests are not phone evidence, MC-12.2).
- [x] Follow-up requests sent to `APP/` and `KRN/` on `internal-dev-messages` and recorded in `issues/requests-APP.md` and `issues/requests-KRN.md`.
- [ ] End-to-end auto-rotation observed on the POCO C40 once KRN's I2C5 grant + compositor rotation and APP's menu lock land (MC-12.1).

## Progress on the phone (2026-12-13)

Run `20261213T181952Z-accel-probe` (2026-12-13 18:19 UTC, `tools/jr510_uboot/probe-accel.sh --probe` over `uboot-session.sh`, no `boot_a` reflash, U-Boot `MIND Core U-Boot, POCO C40 (JLQ JR510), 100005-MOB-0027`, returned cleanly to stock fastboot in 52 s; this phone and build only, MC-12.1):

- **Top mailbox `GEN_REG0..7` (`0x34500150..0x3450016C`):** `0000ffff 00000000 00000000 00000000 0000c8c8 0000c8c8 00003303 0000c000` (hub idle; load address `(GEN_REG6 << 16) | GEN_REG7 = 0x3303c000`).
- **`sshub` SRAM (`0x3303c000..0x3303c01F`):** all `0x00000000` (`sshub.bin` not loaded; no CM4 interference).
- **Clocks & pins (read before any write):**
  - `TOP_CRG+0x120` (`0x34511120`): `0x00000025` (`i2c5_ic_clk_src` gate already ON, mux already `2` = `pll_comm_12d` 66.67 MHz);
  - `CM4_SYSCTRL+0x00C` (`0x3410300C`): `0x0002fcfd` (`i2c5_pclk` bit 5 and `i2c5_ic_clk` bit 6 already ON);
  - `PINCTRL` pins 22–23 (`0x34501058..0x3450105C`): `0x00000200 0x00000200` (mux 0 = `i2c5` already), set to `0x00000100` (pull-up).
- **DesignWare I2C5 (`0x34100000`):** directly accessible from AP: `IC_COMP_PARAM_1 = 0x000f4fae`, `IC_COMP_VERSION = 0x3230322a` (v2.02a), `IC_COMP_TYPE = 0x44570140`.
- **I2C5 accelerometer probe (400 kHz, `IC_CON = 0x65`, HCNT `0x2b`, LCNT `0x6f`, SDA_HOLD `0x15`):**
  - `0x18` reg `0x0F` (SC7A20 `WHO_AM_I`): `IC_STATUS = 0x0000000e` (`RFNE | TFE | TFNF`), `IC_RXFLR = 1`, `IC_TX_ABRT_SOURCE = 0x00000000`, `IC_DATA_CMD = 0x00000011` → **Silan SC7A20 confirmed fitted on this phone**.
  - `0x27` reg `0x01` (DA215S `CHIP_ID`): `IC_STATUS = 0x00000006`, `IC_RXFLR = 0`, `IC_TX_ABRT_SOURCE = 0x00000001` (`ABRT_7B_ADDR_NOACK` → not fitted).

## Bench samples (2026-12-15)

- On the bench phone, `probe-accel.sh --samples` with the checked U-Boot session helper used I2C5 without flashing. In both runs WHO_AM_I was 0x11, all four bursts returned six bytes, and TX_ABRT_SOURCE stayed zero. The phone returned to stock fastboot after each run.
- `20261214T231603Z-accel-samples` at 143da7590. The initial face-up Z sample was 367 mg. The next three were 998, 982 and 976 mg. These four bursts are fixtures in `tests/jr510_accel_host.rs`.
- `20261214T232828Z-accel-samples` at 4307cac04 with a one-second settling pause. Raw XYZ in mg: (-3,39,980), (3,37,986), (-5,31,986), (0,62,982). The positive Z axis is consistent with a face-up screen. At that point X and Y signs still needed upright and side measurements.
- The driver now rejects an incomplete controller disable and drops a pending orientation on a missed sample. Both bare-metal targets built. All 12 host tests passed, including the captured bursts, timeout recovery and lock retention. These observations do not establish rotation in the compositor. The I2C5 grant, software rotation, menu integration and a phone test remain open.

## Mount calibration on the phone (2026-12-15)

With the screen facing the observer and USB below it (054308Z-accel-upright), Y was -707 to -746 mg with positive Z due to the stand tilt. With USB on the observer’s right (054554Z-accel-usb-right), X was -1005 to -1011 mg. All eight reads had six available bytes and no controller abort. Both used the SC7A20 at 0x18 from the U-Boot bench 1beb538d5. Together with the face-up samples this gives diag(-1, -1, +1) in the classifier’s coordinates. An explicit matrix remains authoritative. DA215S has no measured correction.

The host fixture replays the eight six-byte bursts and checks portrait then counterclockwise landscape on the third consecutive sample of each series. This covers sensor mounting and classification only. Compositor rotation and lock remain open.

## Sensor and compositor integration (2026-12-16)

The presentation profile requires the exact clocked I2C5 page on frost. It restricts orientation reports to the calibrated SC7A20. After three consecutive readings the service reports the turn to the compositor. With USB on the viewer's right the sensor reports Landscape90 and the compositor rotates the pixels clockwise into the portrait scan. Flat or interrupted samples reset the candidate. IPC gives up after 100 ms, retries a settled direction after 500 ms on failure and refreshes it after two seconds on success so a restarted compositor can catch up. The bootloader, touch mapping, orientation client and presenter still require a joint run on hardware.

## Handset check (2026-12-16)

Paired loader bdb5c35b0, AArch64 presentation 61eae6924, signed version 21. The SC7A20 answered with ID 0x11 on I2C5. Its 100 ms poll delivered portrait and landscape turns with the lock off. The owner saw the aquarium in both orientations, confirmed the screen followed the handset and could use the menu. The desktop returned in landscape after a new session. See [100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md) for the sizes and times. The menu lock and its end-to-end check are still outstanding.

## Related

- [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md): mobile stand main task.
- [100005-DRV-0145](100005-DRV-0145-poco-c40-touch-panel.md): `nvt_ts` over CM4-domain `ssi1` (`0x34102000`), the template for U-Boot clock/pin setup and single-page MMIO lending.
- [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md): JR510 exact-tuple node bindings in `init`.
- [100005-KRN-0382](../issues-done/100005-KRN-0382-a-menu-key-code.done): `KEY_MENU` (Power held 2 s) for the phone menu.
- `internal-dev-messages`: `APP/2026-12-13T1702Z-MOB-the-phone-ran-wm-by-touch-rotation-and-rounded-corners.md` and `KRN/2026-12-13T1702Z-MOB-screen-rotation-for-the-phone-compositor.md`.
