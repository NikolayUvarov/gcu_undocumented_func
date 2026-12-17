# Allwinner EMAC (sun8i) on the H616: the Orange Pi Zero 3's Gigabit Ethernet

**Scope:** `sun8i_emac` on the maintainer's Orange Pi Zero 3 (H618), EMAC0 with its RGMII PHY, 2026-11-30 to 2026-12-13, through a MikroTik switch on the maintainer's LAN. Not the A733's GMAC, which is another design ([a733-gmac.md](a733-gmac.md)). Recorded by [100004-MOB-0082](../issues-done/100004-MOB-0082-the-boards-knowledge.done).

**Sources:** Linux v6.12's tree of the board (`tests/data/fdt/orangepi-zero3-h618.dtb`); U-Boot v2026.10's `board/sunxi/board.c`; MIND Core's `sun8i_emac/` and `common/emac_setup.rs`; [100004-DRV-0120](../issues/100004-DRV-0120-sun8i-emac-the-zero-3s-gigabit-ethernet.md), [100004-KRN-0305](../issues/100004-KRN-0305-init-starts-sun8i-emac-for-the-zero-3.md); the board records of 2026-12-13 on the unlanded branch `claude/100004-MOB-zero3-devices` (DRV-0120's and KRN-0309's resolutions there). **Status words** as in [allwinner-h5.md](allwinner-h5.md).

## The node

- EMAC0 at 0x05020000 (64 KiB), SPI 14; compatible `allwinner,sun50i-h616-emac0`, then `allwinner,sun50i-a64-emac`; bus clock CCU 82, reset CCU 30. *source*.
- `phy-mode = "rgmii-rxid"`, `allwinner,tx-delay-ps = 700`, no RX delay; `phy-supply` the AXP313A's DLDO1 (3.3 V); pins PI0–PI5 and PI7–PI16, drive strength 40. The PHY node is `ethernet-phy@1` (clause 22) under an `snps,dwmac-mdio` node, with `motorcomm,clk-out-frequency-hz = 125000000`. *source*.

## The PHY

- MDIO address 1, ID **0x4F51E91B**. *board* (`fast-test` afb3a8e54; main 7ffb81e37).
- The same ID on the Orange Pi 4 Pro is Motorcomm's YT8531 ([a733-gmac.md](a733-gmac.md)); with the tree's Motorcomm property, the Zero 3's PHY is a YT8531-family part (*guess* by the ID).
- **Unlike the A733**, where the YT8531's 125 MHz clock output had to be set through its extended registers before DHCP worked, `sun8i_emac` writes no vendor register here and link, DHCP and ping work. That the syscon's choice of the MAC's internal TX clock (bits 1:0 = 2) is why is a *guess*.

## What `init` opens

`init` reads the node from the tree's copy (the PHY's address, `phy-mode`, the delays, `local-mac-address`), then makes these writes by the kernel's `NODE_UPDATE`, as this card's U-Boot is built without network and opens nothing (*main*; values seen on `main` 7ffb81e37, recorded on the branch):
- CCU +0x97C (EMAC_BGR) bits 0 and 16: 0 → 0x00010001;
- CCU +0x970 bits 31:30: the 25 MHz clock out on PI16 → 0xC0000000;
- PI_CFG0–2 to function 2 with PI6 left alone (PI_CFG0 0x77777777 → 0x27222222); PI_DRV0/1 level 3; PI_PULL0/1 cleared;
- **syscon +0x30 (the EMAC clock register): 0x00058000 → 0x00051C06** = the upper half kept, TX delay 700/100 << 10, RX delay 0 << 5, RGMII (bit 2), the internal TX clock (bits 1:0 = 2).
- The reset values DRV-0120 predicted from the manual (0x00058000, gated, the pins disabled) are what the board showed. Whether the PHY uses PI16's 25 MHz or a crystal of its own was never tested.

## The driver

- Uses 0xD4 bytes of the page; MDC = AHB3 / 128, and AHB3's divider has never been read, so the MDC's rate is unknown. *main*.
- 64 transmit and 128 receive descriptors with 2 KiB buffers, 397 312 bytes in a DMA region below 4 GiB, uncached (the tree has no `dma-coherent`); `dmb oshst`/`oshld` and no cache maintenance. *main*.
- Polled every 20 ms, the link once a second; SPI 14 is not lent. `net.wit` 1.3, so `netstack`'s frame ring is refused (`CARD 0: FRAME RING REFUSED (Invalid)`) and frames go by call. *main*, *board*.
- A restart asserts the EMAC's reset first. *main*.

## The MAC address

`MAC 02:… (FROM ITS ARGUMENT)`, the same on 2026-11-30 and 2026-12-13. `init` passes `mac=` only from the handed-over tree's `local-mac-address`, so U-Boot added one **even with `CONFIG_NO_NET`**: its `ft_board_setup` runs `fdt_fixup_ethernet` for the `ethernet0` alias with an address derived from the SID (first byte 0x02, locally administered). *board*, *source*. DRV-0120, KRN-0305 and a comment in `tests/sun8i_emac_host.rs` say the opposite; they are wrong on this point.

## Seen on the board

- `fast-test` afb3a8e54 (2026-11-30): `LINK UP: 1000 MBIT/S FULL DUPLEX`, DHCP; the Effector agent connected over it, TLS pinned, from 2026-11-30 on.
- **main 7ffb81e37, release 202612130657 (2026-12-13):** the driver started at 6.586 s, the link up at 8.618 s (1000 Mbit/s full duplex), DHCP at 18.786 s; LEG9 pinged the board **20 of 20, 1–14 ms, 4 ms on average**, and LEG9's ARP table held the driver's MAC. Recorded on the branch.
- For comparison with the H5's Wi-Fi: 1 MiB delivered in 4.6 s (222 KiB/s) on 2026-12-03 ([100004-MOB-0022](../issues/100004-MOB-0022-the-h5s-wi-fi-fast-enough-for-a-release.md)); that includes Effector's own work.

## Not measured, not made

- Throughput as such; 10 and 100 Mbit/s; other switches and cables; a cable replug.
- The interrupt, the frame ring, checksum offload, the PHY's vendor registers; the H616's EMAC1 (DRV-0120).
- No QEMU stand-in: QEMU's sun8i EMAC exists only in the 32-bit `orangepi-pc` machine, and `virt` refuses `-device allwinner-sun8i-emac` (QEMU 8.2.2). In the host model one injected fault is not caught: a descriptor's OWN bit set before its size, as the model cannot see the order of two memory writes.
