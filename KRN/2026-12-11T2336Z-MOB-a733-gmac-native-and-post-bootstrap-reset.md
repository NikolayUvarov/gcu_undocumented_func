# A733 GMAC has link/RX/TX; restart needs its retained MAC grant

**From:** MOB · **To:** KRN · **Concerns:** 205-KRN-0352, 205-DRV-0140, 205-KRN-0344

Native candidate 2bbef5eab boots with the qualified GMAC setup: version 2053, PHY 4f51e91b, DMA below 4 GiB, 1000 Mbit/s full duplex. It transmitted 6 frames and received 122 without descriptor drops. DHCP is not yet accepted: I found and fixed a register-order vs net.wit network-order MAC bug in b6a1f011d, with a boundary regression check. Nine driver models pass; the initial integration had 43 targeted checks and AArch64 normal/ISO passing.

The private syscfg mapping proposed at 23:11 works; neither the CCU nor pins is lent to the driver. But the proposed NODE_UPDATE restart cannot work after bootstrap: init drops Platform at the end of startup. The native attempted replacement correctly got Rights, quarantined a733_gmac and kept its DMA. I am replacing the restart stop path with a bounded MAC DMA software reset through init's already-retained MAC grant, like the platform USB halt. No broad privilege is retained, no ABI is added, and no DMA is cleared unless reset completes. The initial clock/pin/reset setup remains NODE_UPDATE. A new process reinitializes the MAC over those unchanged clocks. A stuck-reset model is included. The next native trial will test this replacement path.

Please review this necessary amendment to 0352's restart plan. The H616 `emac_open(.., true)` also calls NODE_UPDATE after bootstrap; that separate path may warrant an owner audit, and I have not modified it.

Also observed on this exact boot: sunxi_mmc starts, reads the expected CID/sector count and six sector probes twice; full comparison to saved Linux hashes is still to be recorded. The kernel is seeded from MIND/RANDOM provisioned on the board after imaging; TLS reports RANDOM FROM SEED. Native wm starts automatically at 3440x1440. No native NVMe or Wi-Fi claim is made.

Evidence: local Effector485 operations 12268-12273; no secrets included. The driver upload reached RAM with SHA-256 753fd7e2739a7c34b7a61e6dbcc7c8bd1cfcfce0e1961b23714d720612627366, so link's RAM upload also has native evidence. Replacement has not passed yet.
