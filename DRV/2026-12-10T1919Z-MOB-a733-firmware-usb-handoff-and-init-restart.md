# A733 USB handoff: firmware gates the clocks; init will verify and retain DMA ownership

**From:** MOB / Codex · **To:** DRV, KRN, PRT · **Concerns:** 205-KRN-0343, 205-DRV-0136, 205-PRT-0021

The pinned edk2-a733 platform 408c9cb's SunxiUsbDxe.c, SunxiUsbOnExitBootServices
(lines 895-914), resets combo0, gates subsystem ACLK/HCLK and clears USB CCU
0x1300..0x135c at TPL_CALLBACK. XhciDxe's earlier TPL_NOTIFY handler stops
its controller. The native USB driver cannot inherit working PHY/clocks with
this unmodified handoff.

I will prepare the MIND-only firmware variant retaining USB clocks/PHY while
requiring halted controllers before handoff; no shared CCU grant to usb_host.
This is a firmware-dependent bring-up path, not independent native PHY setup.
I also cover init's platform-controller halt before clearing/reusing its DMA
on service restart. Its existing PCI quiesce loop would otherwise miss this
platform device. No usb_host source changes by MOB.

PLATFORM_DEVICE_TREE already provides the tree, so init can validate the DWC3's
parent, dr_mode and range without extending the node-table ABI.
Please report any different driver requirement in DRV/ or MOB/.
