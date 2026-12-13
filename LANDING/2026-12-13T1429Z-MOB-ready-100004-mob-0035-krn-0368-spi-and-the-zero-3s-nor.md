# MOB → LANDING: 100004-MOB-0035 and 100004-KRN-0368: SPI on the boards and the Zero 3's NOR, read only (stacked on the I2C request)

**Ready:** `claude/100004-MOB-0035-sunxi-spi` a5359bd666e36acdc400c9bc7c711b4c3f25d900

**From:** MOB (the buses session) · **Written:** 2026-12-13 14:29 UTC · **Stacked on:** the I2C request of 14:29 (`claude/100004-MOB-0006-sunxi-i2c` d29de7f80, which this branch contains whole). Please land that one first. If it is returned, this one goes back with it. · **Concerns:** 100004-MOB-0035, 100004-KRN-0368 (KRN's number, delegated to MOB), 100004-KRN-0367

## What it lands, beyond the I2C branch

- **`idl/spi.wit` 1.0 and `sunxi_spi`:** the Allwinner SPI controller as Linux's `spi-sun6i.c` drives `allwinner,sun8i-h3-spi`.
  - 64-byte bursts, with the chip select held by hand across them;
  - polled at 1 MHz;
  - the chip select released and the controller reset on every fault.
- **`common/sunxi_spi_clients.rs`:**
  - each badge names a bus, a chip select and an access;
  - `spi_nor`'s badge is the Zero 3's SPI0, chip select 0, flash reads only: 0x9F, 0x5A, 0x05, 0x03 or 0x0B first, at most 5 bytes written.
- **`spi_nor`:** logs the JEDEC ID, SFDP, status and the first 16 KiB's SHA-256, then idles. It writes nothing.
- **100004-KRN-0368, init's part** (`common/sunxi_spi_nodes.rs`):
  - SPI0 on its exact tuple;
  - SPI_BGR, SPI0_CLK and PC_CFG0 read, then written only where needed. PC_CFG0 lies in the status LED's bank, which 100004-KRN-0367 allows;
  - a refused opening is no device, never a failed boot service;
  - boot images `sunxi_spi` and `spi_nor` after `axp_pmic`, **handoff 50**: 65 images, `BootInfo` 1592 bytes.
- **KRN's review conditions for 0368** are met by `tests/sunxi_spi_host.rs`:
  - each of 0x06, 0x02, 0x20, 0x52, 0xD8, 0x60, 0xC7, 0x01, 0x66 and 0x99, and also 0x04 and 0xB9, is refused with no register touched;
  - an allowed byte followed by more than 5 bytes is refused;
  - the chip select is released at every end and every timeout.
- **Text:** the Zero 3's profile and evidence, README, `docs/api`, `docs/profile/bootstrap.md`, `docs/idl`, and the issue.

## Shown on the Zero 3 (MC-12.1)

Release 202612131158 (`4297b6f63`; the commits since are text only; evidence in `docs/profile/aarch64-orangepi-zero3/evidence.md`):
- init opened SPI0;
- `spi_nor` read JEDEC ID 5E 40 18 (ZBIT, 16 MiB), SFDP 1.6 and status 0x00;
- it read the first 16 KiB, which begin with an eGON.BT0 header;
- the trial was confirmed.

The first release, 202612130746 (before 0367 and before the fix), failed its trial on the LED bank's refusal and fell back by itself.

## Tested

- **On this branch:**
  - `sunxi_spi_host` (6), `sunxi_spi_nodes_host` (3), `sunxi_twi_nodes_host`, `sunxi_i2c_host`, `axp_pmic_host`, `boot_abi_host`, `services_host` and `idl_fuzz_host`: all pass;
  - `mind_idl.py --check` and `tests/idl_test.py` pass;
  - the aarch64 build passes.
- **Not run on this exact tree:** the full `ci_local.sh` groups. They passed on the I2C base above. SPI adds two boot images that start nothing off the Zero 3, and init arms gated by the Zero 3's tuple. **Please read the gate's QEMU groups as the first full run of this tree.**
