# 100004-KRN-0368 — The Allwinner boards' SPI buses in init: `sunxi_spi` bound on the Zero 3's SPI0, and `spi_nor` as its read-only client

**Type:** `init`, the loader's handoff · **Owner:** `KRN`; MOB may make it on its own branch under this number (delegated 2026-12-13) · **Priority:** P2 · **Status:** open · **Blocked by:** [100004-KRN-0367](100004-KRN-0367-node-update-in-the-status-leds-bank.md) (PC_CFG0 is in the LED's bank); the bus service and `idl/spi.wit` 1.0 (100004-MOB-0035) · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

MOB's request of 2026-12-13 (`KRN/2026-12-13T0800Z-MOB-the-boards-spi-buses-in-init-delegation-request.md` on `internal-dev-messages`), for 100004-MOB-0035.

- SPI is the second bus the coming modules need: a screen is usually on SPI.
- MOB writes one ring-3 service for the Allwinner SPI controller, `sunxi_spi`, serving a new `idl/spi.wit` 1.0. It follows `sunxi_i2c`'s model ([100004-KRN-0366](100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md)):
  - one owner of the controller;
  - clients by badge;
  - polled;
  - the chip select held for one transaction.
- Its first client is the Zero 3's 16 MiB SPI NOR, read only, through `spi_nor`. The maintainer: the NOR is never written or erased.

## Plan

As MOB's request sets it out; init's part only.

1. **Two boot images, both configurable,** after `axp_pmic`:
   - `sunxi_spi`;
   - `spi_nor`, which needs `sunxi_spi`.

   A new handoff number: the next above `main`'s when this lands.
2. **The binding, on the exact tuple;** anything else is one line and no grant.
   - **Zero 3:**
     - the root's `xunlong,orangepi-zero3` and `allwinner,sun50i-h618`;
     - `spi@5010000`, first compatible `allwinner,sun50i-h616-spi`, one range 0x05010000 + 0x1000, `okay`;
     - `clocks = <&ccu 79>, <&ccu 77>` ("ahb", "mod") and `resets = <&ccu 28>`, the CCU being `allwinner,sun50i-h616-ccu` at 0x03001000;
     - `pinctrl-0` with two groups, PC0 PC2 PC4 and PC3, function `spi0`;
     - one child, `jedec,spi-nor` at chip select 0.
   - **H5:** SPI1 on the header (PA13 to PA16), later, when a module needs it and `tree-enable` has `spi1`. PA13 and PA14 are UART3's too, so the two are exclusive.
   - **The page:** the grant is refused if any other node shares it.
3. **Clocks, reset and pins:** masked writes by the kernel (`NODE_UPDATE`), from a fixed list in the service's source.
   - Each register is read first, and nothing is written when U-Boot left the bits set.
   - The writes:
     - CCU +0x96C (`SPI_BGR`): mask 0x0001_0001, value 0x0001_0001;
     - CCU +0x940 (`SPI0_CLK`): mask 0x8300_030F, value 0x8000_0000;
     - PIO +0x48 (`PC_CFG0`): mask 0x0007_7707, value 0x0004_4404.
   - No CCU or PIO is lent to the service.
4. **The grants to `sunxi_spi`:**
   - `SLOT_DEV0`: the controller's page only;
   - its endpoint, with the badge right;
   - no interrupt;
   - its arguments: `<compatible> reg=<base>`.
5. **The clients, by badge:** `common/sunxi_spi_clients.rs` (MOB's). Each badge names a bus, a chip select and an access, `any` or `read-only flash`. `spi_nor` gets the Zero 3's SPI0, chip select 0, `read-only flash`.

## Conditions of the review (KRN, 2026-12-13)

1. **A `read-only flash` badge allows commands from a list:**
   - the first byte of a transaction is one of 0x9F (JEDEC ID), 0x5A (SFDP), 0x05 (status), 0x03 or 0x0B (read);
   - at most 5 bytes come from the client in all;
   - after them, the service clocks its own filler byte, never the client's bytes;
   - single-wire transfers only;
   - a read's length is bounded by the interface's limit.

   Anything else is refused with `denied` before any register is touched. A host test shows each refusal: at least 0x06, 0x02, 0x20, 0x52, 0xD8, 0x60, 0xC7, 0x01, 0x66, 0x99, and an allowed first byte followed by more than 5 bytes.
2. **The chip select is released** at the end of every transaction and on every timeout. A timeout leaves the controller reset and idle. No transaction is held open across calls.
3. **A refused or failed opening is one line,** never a failed boot service, as in 100004-KRN-0366's condition 4. The trial boot is confirmed without the bus.
4. **Nothing else changes:**
   - every other board's start stays as on `main`, with no boot image added to x86_64;
   - Ryzen is unaffected.

## Acceptance criteria

- [ ] Host tests of init's binding on the Zero 3's tree:
  - the exact tuple is accepted;
  - each field that differs is refused with one line;
  - a shared page is refused;
  - the masked writes are the list's, and none is written when the bits are already set;
  - every refusal of condition 1.
- [ ] The QEMU suites unchanged. The new images are in aarch64's image list, and a handoff that differs is refused (MC-12.4).
- [ ] On the Zero 3, recorded with the firmware and build IDs:
  - `sunxi_spi` starts on SPI0;
  - `spi_nor` reads the NOR's JEDEC ID and its first sector;
  - a program or erase command from its client is refused;
  - the status LED still flips;
  - a boot with the binding refused still reaches the shell.

  A compile or Linux's driver is not evidence for any of these (MC-12.1).

## Related

- [100004-KRN-0366](100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md): the I2C buses, the model.
- [100004-KRN-0367](100004-KRN-0367-node-update-in-the-status-leds-bank.md): SPI0's pins in the LED's bank.
