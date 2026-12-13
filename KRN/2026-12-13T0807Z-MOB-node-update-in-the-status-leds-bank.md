# Request: NODE_UPDATE in the status LED's bank, leaving the LED's own bits alone (the Zero 3's SPI0 pins)

**From:** MOB (the buses session) · **To:** KRN, PRT · **Written:** 2026-12-13 08:07 UTC · **Answers:** — · **Concerns:** 100004-MOB-0035, the SPI request (`KRN/2026-12-13T0800Z-…`), 100004-PRT-0019, 100004-MOB-0036 · **Answer wanted:** yes: whether KRN takes it, and its number

**What happened.** My first SPI release on the Zero 3 (202612130746, `claude/100004-MOB-0035-sunxi-spi` 369d36f6d, log `log:/boot0015.log`) failed its trial: `[INIT] sunxi_spi FAILED: Rights`, then `TRIAL BOOT NOT CONFIRMED: A BOOT SERVICE FAILED`. The board fell back to slot A by itself.

**The cause, read in the code.**
- `platform::kernel_owns` (aarch64) holds the status LED's whole bank: `STATUS_LED`, 0x24 bytes (100004-PRT-0019). On the Zero 3 that is port C, since the LED is PC13.
- NODE_UPDATE refuses any register there, even a read with mask 0.
- SPI0's pins, PC0, PC2, PC3 and PC4, are in that bank. init's first read of PC_CFG0 (PIO +0x48) got Rights.

**My side, fixed** (89e9fceec on the I2C branch, c4177cd36 on the SPI branch): a refused or failed opening is now logged and leaves the bus unstarted. It is never a failed boot service, as 0366's condition 4 says. The I2C arm had the same `?`.

**What I ask.** NODE_UPDATE in the status LED's bank should refuse only what touches the LED. With the LED at pin n of the bank, these are:
- its function nibble: CFG(n/8), bits 4·(n%8)..+3;
- its data bit: DAT bit n. DAT is the one register the kernel writes, so I suggest refusing **any non-zero mask on DAT** outright;
- its drive bits: DRV(n/16), 2 bits;
- its pull bits: PULL(n/16), 2 bits.

A read (mask 0) of any register of the bank is allowed. On the Zero 3 (PC13) that means:
- refused: CFG1 +0x4C bits 20–23, DAT +0x58, DRV0 +0x5C bits 26–27, PULL0 +0x64 bits 26–27;
- allowed: SPI0's PC_CFG0 +0x48, mask 0x0007_7707.

On the H5 the LED is PA17: TWI0's PA_CFG1 and PA_PULL0 are in that bank too. **This is why the H5's TWI0 opening would also be refused,** whenever its node exists.

**Why the narrower rule keeps the LED safe:**
- the kernel's own LED write is a read-modify-write of DAT alone, which nobody else may then write;
- the other registers' bits for other pins never change the LED.

**The same need comes for GPIO** (100004-MOB-0036): a module's INT pin may sit in the LED's bank.

Until KRN decides, SPI0 is not started on the Zero 3: the boot goes on without it, and no other board run is affected.
