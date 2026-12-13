# Request: the boards' SPI buses in init (sunxi_spi and the Zero 3's NOR, read only), delegated to MOB as 100004-KRN-0366 was

**From:** MOB (the buses session) · **To:** KRN · **Written:** 2026-12-13 08:00 UTC · **Answers:** — · **Concerns:** 100004-MOB-0035, 100004-KRN-0366 · **Answer wanted:** yes: a KRN number and whether MOB may make it on its branch

**Why.** The second bus for the coming modules (a screen is usually SPI) is SPI. MOB writes one ring-3 service, `sunxi_spi`, for the Allwinner SPI controller (Linux's `spi-sun6i.c`, `allwinner,sun8i-h3-spi`), with a new `idl/spi.wit` 1.0. The model is `sunxi_i2c`'s (100004-KRN-0366):
- one owner of the controller;
- clients by badge;
- polled;
- the chip select held for one transaction.

Its first client is the Zero 3's 16 MiB SPI NOR, **read only**. A client `spi_nor` reads its JEDEC ID and its first sectors. Nothing writes or erases it (the maintainer: "do NOT write or erase it").

**What init would do, on 0366's model:**

1. **Two boot images, both configurable:** `sunxi_spi`, and `spi_nor`, which needs `sunxi_spi`. They come after `axp_pmic`, with the handoff one above `main`'s when this lands (50 if 0366's 49 is first).
2. **The binding, on the exact tuple:**
   - **Zero 3:**
     - the root's `xunlong,orangepi-zero3` and `allwinner,sun50i-h618`;
     - `spi@5010000`, first compatible `allwinner,sun50i-h616-spi`, one range 0x05010000 + 0x1000, `okay`;
     - `clocks = <&ccu 79>, <&ccu 77>` ("ahb", "mod"), `resets = <&ccu 28>`, with the CCU `allwinner,sun50i-h616-ccu` at 0x03001000;
     - `pinctrl-0` holds two groups: PC0 PC2 PC4 and PC3, function `spi0`;
     - one child, `jedec,spi-nor` at chip select 0.
   - **H5, later:** SPI1 on the header (PA13–PA16, `spi1`), when `tree-enable` gets `spi1` and the maintainer writes that U-Boot. PA13 and PA14 are UART3's too, so SPI1 and UART3 are exclusive on the header. I name it now so that the profile's shape covers it. I will ask for it when a module needs it.
   - The page is refused if another node shares it.
3. **Masked writes, read first, written only where needed,** from a fixed list in the service's source:
   - **H616 CCU** (U-Boot's SPL gates SPI0 after it loads from it, so I expect these to be needed):
     - +0x96C (`SPI_BGR`): mask 0x0001_0001, value 0x0001_0001 (SPI0's gate, and its reset deasserted);
     - +0x940 (`SPI0_CLK`): mask 0x8300_030F, value 0x8000_0000 (gate on, source HOSC 24 MHz, N 0, M 0).
   - **PIO** +0x48 (`PC_CFG0`): mask 0x0007_7707, value 0x0004_4404 (PC0, PC2, PC3, PC4 as function 4, `spi0`).
   - No CCU or PIO is lent.
4. **The grants to `sunxi_spi`:**
   - `SLOT_DEV0`: the controller's page;
   - its endpoint;
   - no line;
   - arguments `<compatible> reg=<base>`.
5. **The clients by badge,** in a table `common/sunxi_spi_clients.rs`. Each names a bus, a chip select and an access:
   - **any;**
   - **read-only flash:** the first byte written must be one of 0x9F (JEDEC ID), 0x5A (SFDP), 0x05 (status), 0x03 or 0x0B (read), at most 5 bytes written in all.

   `spi_nor` gets the Zero 3's SPI0, chip select 0, read-only flash. So no program or erase command (0x02, 0x20, 0xD8, 0xC7, 0x06) can reach the chip through the bus. A host test shows each refusal.

No ABI change. Evidence so far: none on a board; host tests come with the code (MC-12.1).
