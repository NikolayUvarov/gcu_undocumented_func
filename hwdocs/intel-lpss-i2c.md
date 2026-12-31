# Intel LPSS (Serial IO) I2C: a DesignWare master behind a PCI function

**Scope:** Alder Lake-N's LPSS I2C functions `8086:54E8`, `54E9`, `54EA` and `54EB`, as UN-F9B (Intel N95) has them. The driver is `i2c_hid` ([100006-DRV-0159](../issues/100006-DRV-0159-un-f9b-touch-goodix-over-i2c-hid.md)).

**Sources:** each fact names its own.
- Linux v6.12, used for facts only (GPL-2.0; no code taken): `drivers/mfd/intel-lpss.c`, `drivers/mfd/intel-lpss-pci.c`, `drivers/i2c/busses/i2c-designware-common.c`, `i2c-designware-master.c` and `i2c-designware-core.h`.
- `jr510_accel/src/dw_i2c.rs` (100005-MOB-0046): the DesignWare register set as MIND uses it on the POCO C40.
- UN-F9B's Windows device list (the board doc).
- Facts read from the machine under MIND are marked with the boot they come from.

## The function

- **Its BAR0** holds three blocks (`intel-lpss.c`):
  - the DesignWare I2C block at +0x000, 0x200 bytes;
  - the LPSS private registers at +0x200, 0x100 bytes;
  - the function's own DMA (iDMA64) at +0x800, which `i2c_hid` does not use.
- **The private registers** (`intel-lpss.c`, offsets from BAR0):

  | Offset | Name | Use |
  |---|---|---|
  | 0x204 | RESETS | bits 1:0 the function, bit 2 its DMA; 0 holds them in reset. Linux writes 0, then 0x7 (`intel_lpss_init_dev`, `intel_lpss_deassert_reset`) |
  | 0x210, 0x214 | ACTIVELTR, IDLELTR | latency tolerance; not written by `i2c_hid` |
  | 0x240 | REMAP_ADDR | the BAR's address, for the DMA; not written by `i2c_hid` (no DMA) |
  | 0x2FC | CAPS | bits 7:4 the function's kind (0 I2C, 1 UART, 2 SPI); bit 8 set means no DMA |

- **Its clock.** Linux's `intel-lpss-pci` gives 54E8–54EB `bxt_i2c_info`: 133 MHz, an SDA hold of 42 ns, and fall times of 171 ns for SDA and 208 ns for SCL. For I2C, Linux registers the clock with no gate and no divider (`intel_lpss_register_clock`, where only UART and SPI get a divider). No register reports the rate.
- **Power.** A function left in D3 reads all ones. Only the kernel writes configuration space, so `i2c_hid` stops and says so.

## The DesignWare block

These are the registers `i2c_hid` uses, with the offsets of `jr510_accel/src/dw_i2c.rs` (and Linux's `i2c-designware-core.h`):

| Register | Offset | Use |
|---|---|---|
| IC_CON | 0x00 | master, fast speed (2 << 1), restart on, slave off |
| IC_TAR | 0x04 | the device's 7-bit address; written while the block is disabled |
| IC_DATA_CMD | 0x10 | a byte to send, or a read (bit 8); STOP after it (bit 9), RESTART before it (bit 10) |
| IC_FS_SCL_HCNT, _LCNT | 0x1C, 0x20 | fast mode's SCL counts |
| IC_RAW_INTR_STAT | 0x34 | bit 6, a transfer aborted |
| IC_CLR_INTR, IC_CLR_TX_ABRT | 0x40, 0x54 | read to clear |
| IC_ENABLE, IC_ENABLE_STATUS | 0x6C, 0x9C | enabled when bit 0 of the status follows |
| IC_STATUS | 0x70 | activity (bits 0 and 5), TX FIFO empty (bit 2) |
| IC_TXFLR, IC_RXFLR | 0x74, 0x78 | the FIFOs' levels |
| IC_SDA_HOLD | 0x7C | SDA hold in clock counts |
| IC_TX_ABRT_SOURCE | 0x80 | why: address NACK (bit 0), data NACK (bit 3), arbitration lost (bit 12) |
| IC_COMP_PARAM_1 | 0xF4 | TX depth less 1 in bits 23:16, RX depth less 1 in bits 15:8 |
| IC_COMP_VERSION, IC_COMP_TYPE | 0xF8, 0xFC | IC_COMP_TYPE reads 0x44570140 ("DW", 0x0140) |

- **Fast mode's counts**, without ACPI's (`i2c-designware-common.c`, `i2c-designware-master.c`):
  - HCNT = round(clock × (600 ns + SDA fall)) − 3;
  - LCNT = round(clock × (1300 ns + SCL fall)) − 1.

  At 133 MHz with Broxton's falls this gives 100 and 200, and an SDA hold of 6 counts (42 ns, rounded up). ACPI's `FMCN` method on the controller returns (HCNT, LCNT, hold), and Linux prefers it (`i2c_dw_acpi_configure`).
- **STOP and an empty FIFO.** Linux sets STOP on the last byte. Its comment in `i2c-designware-master.c` says that IC_EMPTYFIFO_HOLD_MASTER_EN "cannot be detected from the registers". A master without it sends STOP whenever its TX FIFO runs empty. So `i2c_hid/src/xfer.rs` queues a message's commands ahead of the bytes coming back, as many as the FIFOs hold. `tests/i2c_hid_host.rs` shows `jr510_accel`'s one-byte-at-a-time transfer letting the FIFO run empty mid-message.

## On UN-F9B

Not yet observed under MIND.
