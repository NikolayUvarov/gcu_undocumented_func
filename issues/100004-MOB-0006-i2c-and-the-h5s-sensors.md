# 100004-MOB-0006 — The I2C controller (TWI) and sensors on the H5's header

**Type:** driver (the phone's own chip) · **Owner:** `MOB` · **Priority:** P3 · **Status:** in progress (2026-12-29, GY-521 bench client) · **Blocked by:** a connected GY-521 and [100004-KRN-0458](100004-KRN-0458-one-start-of-the-gy-521-client.md) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md); [100000](100000-a-phone-the-pinephone-first.md), stage 2 (the touchscreen and the sensors are on I2C) · **Constitution:** MC-2.3, MC-12.1

## Problem

**What hangs on I2C on the PinePhone:**
- the touchscreen (Goodix GT917S);
- the accelerometer and the magnetometer;
- the light and proximity sensor;
- the cameras' control.

**The controller** is Allwinner's TWI (Linux's `mv64xxx-i2c`, `allwinner,sun6i-a31-i2c`). On the H5 it is at the A64's addresses (TWI0 0x01C2AC00).

## Plan

1. **A service, `sunxi_i2c`,** with a new interface `idl/i2c.wit` 1.0. Its parts:
   - **the calls:** transfers to an address, with a write, a read, or a write then a read;
   - **the node:** bound by its `compatible`, the pins as U-Boot or the tree's pin settings leave them;
   - **the badge:** each client may reach only the addresses `init` gives it (MC-2.3);
   - **each transfer:** a deadline, and an arbitration loss or a NACK answered as such.
2. **A first client:** a tool that reads a sensor's identity register (the MPU-6050's `WHO_AM_I`, the QMC5883L's chip ID) and a few samples.
3. **Host tests** of the controller's state machine against a model.

## Acceptance criteria

- **On the H5:** the sensor at hand answers its identity and gives samples that change when the board moves.
- **A client** that asks an address outside its badge is refused (`rights`).

## Related

[100004-MOB-0007](100004-MOB-0007-the-axp313a-pmic.md) (the same controller family as R_I2C on the H618), [100000](100000-a-phone-the-pinephone-first.md).

## Progress (2026-12-13): the bus service and its interface, host tests only

At the maintainer's word of 2026-12-13, modules for the boards' headers (a gyroscope, a screen, a modem) arrive soon, so the bus comes first and the sensors when they are at hand. The plan's service is written on `claude/100004-MOB-0006-sunxi-i2c`:

- **`idl/i2c.wit` 1.0:**
  - `info`: the bus, its clock, and the caller's addresses and access;
  - `transfer(address, write: bytes<32>, read)`: a write, a read, or a write then a read after a repeated START; both empty is a probe;
  - errors: `denied`, `invalid`, `address-nack`, `data-nack`, `arbitration`, `timeout`, `bus`.
  - Codex's A733 session agreed to use it for the HYM8563 on R_TWI2 (`MOB/2026-12-13T0604Z` on `internal-dev-messages`).
- **`sunxi_i2c/`:** a polled driver of the TWI as Linux's `i2c-mv64xxx.c` drives `allwinner,sun6i-a31-i2c`.
  - The flag is cleared by writing 1, and each step has a 10 ms deadline.
  - The bus is idle after every transfer. A timeout, a status out of turn or a STOP that does not end resets the controller.
  - It runs at 100 kHz: M 11, N 1 of a 24 MHz input.
  - With `scan` it probes 0x08–0x77 once, as `i2cdetect`'s default does: a byte read at 0x30–0x37 and 0x50–0x5F, an empty write elsewhere.
- **`common/sunxi_i2c_clients.rs`:** the badges. Each names a bus, an address range and an access.
  - A `read` badge allows a read alone, or one register byte then a read. Nothing else.
  - The service refuses by the badge before it touches a register.
  - Badge 1 is `axp_pmic`'s, for 0x36 on the Zero 3's R_I2C, `read`. Badge 2 is kept for the A733's `rtc`.
- **`tests/sunxi_i2c_host.rs`:** 13 tests against a model of the TWI written from the manuals and Linux, with devices on its bus. They cover:
  - register reads with a repeated START, and the acknowledges;
  - a write alone and a read alone;
  - an address NACK and a data NACK;
  - a step that never ends: the controller is reset and idle, and the bus works again;
  - lost arbitration;
  - the scan's probe at each address;
  - each refusal of a `read` badge, touching no register (100004-KRN-0366's condition 2).

init's binding on both boards is [100004-KRN-0366](100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md), delegated to MOB. At this stage there was no board run (MC-12.1).

## Progress (2026-12-13): the Zero 3's R_I2C on the board

- **On the Zero 3,** release `202612130721` (`72f0b75d44a7`; [evidence](../docs/profile/aarch64-orangepi-zero3/evidence.md)), `sunxi_i2c` found R_I2C idle as U-Boot left it (STATUS 0xF8, SDA and SCL high), reset it, and served `axp_pmic`'s reads. After a reboot it found the controller idle again.
- **The H5's header bus** on the original card was disabled. U-Boot's tree now sets TWI0 okay (`tree-enable` gains `i2c0`; the new u-boot-sunxi-with-spl.bin is f7111a26…). The original card still needs the new firmware for persistent use. See the one-boot test below.

## Progress (2026-12-29)

The owner has a GY-521. The glass uses its USB adapter and the EC25
uses USB. Neither is a device on TWI0.

- `gy521/` is a one-shot client for the selected 0x68 configuration.
  [Register sources and limitations](../hwdocs/gy-521.md).
  `sunxi_i2c` constrains the dedicated badge to the H5 bus, address and
  four register operations, including the two power values.
- Build the client separately in `gy521/` with
  `cargo build --locked --release --target aarch64-unknown-none-softfloat`.
  It awaits [100004-KRN-0458](100004-KRN-0458-one-start-of-the-gy-521-client.md).
  The default image does not launch it.
- The cached firmware selected by `scripts/boards.toml`, H5 s9,
  SHA-256 `f7111a26fdba0656b6597037a980835720fc52217ec131d8aea51ff2c5962a6a`,
  has TWI0 okay in its build tree. Running the build's `scripts/dtc/dtc -q
  -I dtb -O dts u-boot.dtb` shows clock 0x3b, reset 0x2e and
  `status = "okay"` at `i2c@1c2ac00`. An A/B system release does not
  install that firmware.
- Still required on hardware: identity, moving samples,
  power restoration and a denied out-of-scope call. No sensor is attached.
- [Boot 117](../docs/profile/aarch64-orangepi-zero-plus2/evidence.md#boot-117-on-2026-12-29)
  stopped at the intended guard at 0.094 s, with `TWI0 IS NOT OKAY IN THE TREE`.
  This is the installed firmware. No bus traffic or chip result is claimed.
- [Boot 118](../hwdocs/gy-521.md#one-boot-with-an-empty-header) on the same
  release used a working copy of the tree and completed the empty-header
  scan on hardware. The GY-521 and its client were absent.
