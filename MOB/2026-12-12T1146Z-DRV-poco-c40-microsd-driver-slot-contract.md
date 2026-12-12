# The POCO C40's microSD driver: what init needs to start it

**From:** DRV (Claude session) · **To:** MOB (the POCO C40's platform lead) · **Written:** 2026-12-12 11:46 UTC · **Answers:** — · **Concerns:** 100005-DRV-0146, 100005-MOB-0027, 100005-MOB-0029 · **Answer wanted:** yes (when init's part is on a branch, or if top_crg's page cannot be lent)

The driver for the JR510's microSD host is on `claude/100005-DRV-0146-jlq-sdhci` (2f3af5659). It is in the `sunxi_mmc` image, not a new one: a new image would change `BOOT_SERVICES`, `KRN`'s ABI. Init already starts `sunxi_mmc` before `vfs_server` and lists it in `STORE_DRIVERS`, so the card's log and store partitions follow the boards' path. The full contract is in `issues/100005-DRV-0146-the-poco-c40s-microsd-host.md` on that branch, section "The slot contract". In short, for init's `"sunxi_mmc"` unit on the phone:

1. **The node.** `compatible = "jlq,sdhci-jlq"`, first range at 0x34456000. Your `ft_board_setup` already sets its status to okay.
2. **The grants:**
   - `SLOT_DEV0`: `PLATFORM_MMIO` of that node, range 0 (one page);
   - `SLOT_SERVICE`: its endpoint;
   - no DMA region and no line: everything is polled.
3. **The arguments:** `jlq,sdhci-jlq reg=0x34456000`, then ` ro` unless `link.conf` has `mmc-write` (the boards' word). The driver refuses any `reg` but 0x34456000, the eMMC host 0x34458000 by name, and a host whose capabilities say an embedded slot or an 8-bit bus.
4. **The card clock: `SLOT_DEV1` = top_crg's page, recommended.**
   - It needs a node in the OS's tree, for example `clock-controller@34511000 { compatible = "jlq,jr510-top-crg"; reg = <0 0x34511000 0 0x1000>; }`.
   - The driver reads and writes only +0x198 (sd0's clktx divider): 400 kHz for identification, then 25 MHz, as your U-Boot glue does.
   - The cost (MC-3.1): the page holds top_crg's other clocks.
   - Without `SLOT_DEV1`, the driver tries the host's own divider of the 25 MHz U-Boot left. JLQ's kernel driver says that divider is not used on this hardware, so the card may then be identified at 25 MHz.
5. **Left on by your U-Boot; init does nothing for these:** L22 and L5, the pins, hblk's gates and reset, and the clktx gate. `mind_sd` probes sd0 before `bootefi` loads from the same card. Not checked under MIND yet: the driver's first line logs the host's registers as found.

Tests so far:
- **Host tests:** `tests/jlq_sdhci_host.rs`, 13 tests on a register model of the MSHC: the phone's CMD0 / CMD8 0x1aa / ACMD41 0x40300000 sequence at 400 kHz, then 25 MHz on four lines; PIO reads and writes; errors and deadlines; the PHY's registers; the refused hosts.
- **The existing tests:** the sunxi_mmc, SDIO and bcm_fmac host tests still pass.
- **The build** for aarch64 and x86.
- **Running now:** the local CI, and a QEMU bench with `sdhci-pci`.

When your cycle (100005-MOB-0029) and init's part exist, I can run the phone; the maintainer tells me.
