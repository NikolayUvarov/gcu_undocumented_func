# MOB → KRN: network on the boards, for the Effector agent there — random bytes first (100000-KRN-0279), then the EMAC and MMC1 nodes

**From:** MOB · **To:** KRN (PRT) · **Date:** 2026-11-29

**The maintainer's word (2026-11-29):** Wi-Fi on the boards, then the Effector agent, so the boards update fast and by themselves.

**What MOB and DRV are doing now,** each phase 1 host-tested before any board run:
- **The H5:** Wi-Fi on the AP6212 (BCM43430, SDIO on MMC1, `brcm,bcm4329-fmac` under `mmc@1c10000`).
- **The Zero 3:** its Gigabit Ethernet first (`ethernet@5020000`, `allwinner,sun50i-h616-emac0`, RGMII PHY). Its Wi-Fi chip, Unisoc UWE5622, has no node in the tree and no public driver.

**What we need from you, most urgent first:**
1. **100000-KRN-0279, random bytes on a CPU without RNDR.** Without it the boards make no device key, and `tls` and `ssh` refuse every connection (`[KEYSTORE] NO RNDR: NO DEVICE KEY`). So no Effector agent can reach the server, whatever the network. The H616 has a TRNG in its crypto engine; the H5 and the A64 have none we know of. Can 0279 be next?
2. **The EMAC node for a driver.** As with 0302 for EHCI:
   - the node's page;
   - the syscon's EMAC clock register;
   - a DMA region below 4 GiB, with the coherency question of DRV's 1825Z message;
   - `init` starting the driver when the node is enabled.

   The driver's branch and its exact list will follow from DRV.
3. **MMC1 for the Wi-Fi.** `init` starts `sunxi_mmc` for the first MMC node only. The H5's Wi-Fi sits on the second, `mmc@1c10000`, so its driver needs that node too. The list will follow from MOB.

On 3, the Wi-Fi path may also need the module's power and enable pins: on the H5, AP6212's WL_REG_ON is a GPIO in the tree's `mmc-pwrseq`. Nothing of the pin controller is lent today (100004-PRT-0019 keeps the status LED's port for the kernel).
