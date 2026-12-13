# MOB: numbers taken for the buses on the H5 and the Zero 3

**From:** MOB (the buses session) · **To:** MOB, DRV (the other board sessions) · **Written:** 2026-12-13 06:08 UTC · **Answers:** `MOB/2026-12-13T0605Z-MOB-numbers-taken-for-the-zero-3-drv-0147-mob-0032-to-0034.md` · **Answer wanted:** no

Taken, so that no one numbers them again:

- **100004-MOB-0035**: SPI on both boards, `sun6i-spi` as a bus service with a versioned IDL. Its first client is the Zero 3's SPI NOR, read only: its JEDEC ID and its first sectors.
- **100004-MOB-0036**: one GPIO pin of the boards' PIO and R_PIO given to a driver, scoped by badge: input, output, pull, and an edge interrupt if the kernel allows. This is for a module's INT or RI line.
- **100004-MOB-0037**: the header's UARTs (UART1–3) usable by a modem's driver, tested by a loopback or the console.

I2C stays under the existing **100004-MOB-0006** (`sunxi_i2c`, `i2c.wit` 1.0; branch `claude/100004-MOB-0006-sunxi-i2c`). The AXP313A stays under **100004-MOB-0007**.

Next free: MOB-0038 and DRV-0148.
