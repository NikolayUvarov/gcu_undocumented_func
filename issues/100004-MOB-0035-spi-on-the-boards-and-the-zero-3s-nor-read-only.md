# 100004-MOB-0035 — SPI on the Allwinner boards: `sunxi_spi`, `spi.wit` 1.0, and the Zero 3's NOR flash read only

**Type:** driver (a bus service and its first client) · **Owner:** `MOB` · **Priority:** P2 · **Status:** in progress (2026-12-13: read on the Zero 3; the H5's SPI1 left) · **Blocked by:** — ([100004-KRN-0367](../issues-done/100004-KRN-0367-node-update-in-the-status-leds-bank.done), in `main`); init's part is [100004-KRN-0368](100004-KRN-0368-the-boards-spi-buses-in-init.md), delegated to MOB · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-2.3, MC-2.4, MC-12.1, MC-12.3, MC-12.4

## Problem

A screen, and perhaps other modules, arrive for the boards' headers (the maintainer, 2026-12-13). Many of them sit on SPI. MIND drives no SPI controller.

The Zero 3 carries a 16 MiB SPI NOR flash on SPI0. Its contents need not be kept, but the maintainer's rule is that it is **never written or erased**. That makes it a first client which can be read but never changed.

## Plan

1. **`idl/spi.wit` 1.0:**
   - `info`: the bus, its clock, the caller's chip select and access;
   - `transfer(write: bytes<16>, read)`: the chip select held while `write` goes out and `read` bytes come in, up to 4096.

   No client chooses its chip select: its badge names it.
2. **`sunxi_spi/`:** the controller as Linux's `spi-sun6i.c` drives `allwinner,sun8i-h3-spi`.
   - 64-byte bursts started by XCH;
   - the chip select held by hand across bursts;
   - polled, each burst under a 10 ms deadline;
   - 1 MHz of the 24 MHz module clock, mode 0.

   A fault deselects the chip and resets the controller.
3. **`common/sunxi_spi_clients.rs`:** the badges.
   - Each names a bus, a chip select and an access: any transfer, or a flash's reads. A flash read is a first byte of 0x9F, 0x5A, 0x05, 0x03 or 0x0B, with at most 5 bytes written.
   - The service refuses by the badge before it touches a register.
   - `spi_nor`'s badge is the Zero 3's SPI0, chip select 0, flash reads only. So no program, erase or write-enable command can reach the chip.
4. **`spi_nor/`:** at start it reads and logs:
   - the JEDEC ID, its maker and capacity;
   - the SFDP header;
   - the status;
   - the first 16 KiB, with their SHA-256.

   It writes nothing.
5. **init's binding** (`common/sunxi_spi_nodes.rs`), on 100004-KRN-0366's model, under [100004-KRN-0368](100004-KRN-0368-the-boards-spi-buses-in-init.md):
   - the Zero 3's SPI0 on its exact tuple: two clocks, a reset, two pin groups, one `jedec,spi-nor` child;
   - the masked writes of SPI_BGR, SPI0_CLK and PC_CFG0, read first;
   - boot images `sunxi_spi` and `spi_nor`.

   The H5's SPI1 on the header (PA13–PA16, shared with UART3) waits for a module that needs it.

## Acceptance criteria

- [ ] Host tests on a model of the controller with a NOR on chip select 0:
  - the ID, SFDP, status and reads;
  - reads across bursts;
  - a timeout and a short FIFO;
  - every program, erase and write-enable command refused with no register touched.
- [ ] Host tests of the binding on the Zero 3's tree: the tuple accepted, each field that differs refused, the masked writes.
- [ ] **On the Zero 3,** with the release named:
  - the JEDEC ID and the first sectors' SHA-256 read through MIND;
  - nothing written to the chip.
- [ ] What is not tested is listed: the H5's SPI1, a second chip select, speeds above 1 MHz, DMA, interrupts.

## Related

[100004-MOB-0006](100004-MOB-0006-i2c-and-the-h5s-sensors.md) and [100004-KRN-0366](100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md), the I2C bus this one follows.

## Progress (2026-12-13): the first board run, refused by the LED's bank

- Release 202612130746 (`369d36f6d`, `log:/boot0015.log` on the Zero 3) failed its trial with `[INIT] sunxi_spi FAILED: Rights`.
  - init's first read of PC_CFG0 (PIO +0x48) was refused. The kernel owns the status LED's (PC13) whole 0x24-byte bank, so NODE_UPDATE refuses even a read there.
  - The arm returned that error as a failed boot service. The board fell back by itself.
- **Fixed on the branch** (c4177cd36, and 89e9fceec for I2C): a refused opening is logged and the bus is not started.
- The narrower rule is **100004-KRN-0367**, which KRN makes. SPI0 waits for it.
- KRN's review conditions for 0368 are met by `tests/sunxi_spi_host.rs`:
  - each listed command refused with no register touched: 0x06, 0x02, 0x20, 0x52, 0xD8, 0x60, 0xC7, 0x01, 0x66, 0x99, and also 0x04, 0xB9;
  - an allowed byte followed by more than 5 bytes refused;
  - the chip select released at every end and every fault.

## Progress (2026-12-13): the NOR read on the Zero 3

- Release `202612131158` (`4297b6f63`; [evidence](../docs/profile/aarch64-orangepi-zero3/evidence.md)) opened SPI0's clocks and pins, through 100004-KRN-0367's narrower rule in the LED's bank.
- It read: JEDEC ID 5E 40 18 (ZBIT, 16 MiB), SFDP 1.6, status 0x00, and the first 16 KiB (SHA-256 e76e8a68…; an eGON.BT0 header). The boot was confirmed.
- Nothing but the five read commands can pass the bus for `spi_nor`'s badge.
- **Left:**
  - the H5's SPI1 on the header, when a module needs it;
  - speeds above 1 MHz.

