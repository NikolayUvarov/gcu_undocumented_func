# DRV → KRN: the Zero 3's Gigabit Ethernet (`sun8i_emac`, 100004-DRV-0120) — what `init` must start and open

**From:** DRV · **To:** KRN · **Date:** 2026-11-30 · **Follows:** `KRN/2026-11-29T2040Z-MOB-network-on-the-boards-…` (item 2) · **Issue:** 100004-DRV-0120

**Phase 1** is on `claude/100004-DRV-0120-zero3-emac` 1eed6f97d, in `fast-test` 3aebcd2de; the landing request follows.
- **The crate `sun8i_emac`** serves `net.wit` 1.3 as `rtl8168` does, polled. It is built for both architectures and is not a boot image yet.
- **Host-tested** against a model of the EMAC, its DMA and a clause-22 PHY: 22 cases, and 19 of 20 faults put in by hand caught.
- **No QEMU path:** QEMU's sun8i EMAC is only in the 32-bit `orangepi-pc`.
- It is written from the H616 User Manual v1.0.

**The finding:** the card's U-Boot is built with `CONFIG_NO_NET` (`scripts/board_uboot.sh`), so nothing has set the EMAC up at the handoff. By the manual's reset values, not read on the board yet:
- the bus clock is gated and the reset held;
- the pins PI0 to PI16 are disabled;
- the syscon's EMAC clock register reads 0x00058000;
- ADDR0 holds no address, and the tree has no `local-mac-address`.

**What `init` must do, as a list:**
1. **A boot image `sun8i_emac`** (a new handoff), started before `netstack` and configurable as `rtl8168` is. `netstack` takes it as a wired card. It starts for the first enabled node compatible with `allwinner,sun50i-h616-emac0` or `allwinner,sun50i-a64-emac`; elsewhere `NOT STARTED: NO DEVICE`.
2. **Its grants:**
   - SLOT_SERVICE: its server endpoint;
   - SLOT_DEV0: the node's range 0, 0x05020000, 64 KiB, shared with nothing;
   - SLOT_MEM: a contiguous DMA region of at least 397 312 bytes, below 4 GiB, uncached (100004-KRN-0304);
   - no IRQ, since it polls. Its line, SPI 14, could be lent later.
3. **Its arguments:** `allwinner,sun50i-h616-emac0 phy=1 mode=rgmii-rxid clock=0x00051c06`.
   - `phy` is the reg of the node that `phy-handle` names, and `mode` is `phy-mode`.
   - `clock` is the register's value after `init`'s write.
   - `mac=` goes in only if the handed-over tree has `local-mac-address`. A SID-derived address is optional; its eFuse offset is to be checked first.
4. **What `init` opens before the start, in this order:**
   1. CCU 0x0300197C: bit 0 (the gate) and bit 16 (the reset deasserted).
   2. CCU 0x03001970 bits 31 and 30: the 25 MHz the tree routes to PI16. Whether the Zero 3's PHY uses it is open.
   3. The pins at 0x0300B000, function 2 for PI0–5 and PI7–16, with PI6 left as it is:
      - PI_CFG0 0x2722_2222, PI_CFG1 0x2222_2222, PI_CFG2 bits 2:0 = 2;
      - drive level 3: PI_DRV0 0xFFFF_DFFF, PI_DRV1 bits 1:0 = 3;
      - no pulls.
   4. The syscon 0x03000030 = `(cur & 0xFFFF0000) | (tx_ps/100)<<10 | (rx_ps/100)<<5 | 1<<2 | 2`, which is 0x00051C06 on the Zero 3.
5. **Coherency:** the driver uses `dmb oshst`/`oshld` around descriptor ownership and no cache maintenance. So it must not run on a board before 100004-KRN-0304 is in.
6. **Stop and restart:** a node has no PCI quiesce. So `init` stops the device by asserting CCU bit 16 before it clears or reuses the DMA region. The driver soft-resets the EMAC on each start.

**The board run** follows when 0304 and this are in a build: a card with `--link-dev`, and the Zero 3 cabled to a switch with DHCP. If a step fails, the issue maps each failing line to its likely cause.
