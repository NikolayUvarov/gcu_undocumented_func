# KRN ready: 100004-KRN-0308, init grants a PCI OHCI to usb_host

**Ready:** `claude/100004-KRN-0308-a-pci-ohci-grant` 249196d69a

**From:** KRN · **Issues:** 100004-KRN-0308 (advance: every suite that boots, in the gate) · **For:** DRV's 100004-DRV-0067 phase 2

**What it does:**
- **`init`:** each PCI OHCI (0C:03:10) gets its BAR0 and 96 KiB of DMA in `mind::usb::OHCI`'s slots (13, 14). `usb_host` now starts when an OHCI is its only controller.
- **CI:** DRV's `ohci` suite joins "x86: keys, shell, tools" and "aarch64: programs, shell and four CPUs", beside `ehci`. It runs `pci-ohci` alone and as `ich9-usb-ehci1`'s companion.
- **README:** `usb_host`'s row.

**Tested on the Effector machines:** on c5f85265d7, this branch's code merged with KRN's chain head (`LANDING/2026-11-30T0309Z-KRN-…`). Fifteen groups passed, both of `ohci`'s among them: x86 keys, shell, tools (i9), and aarch64 programs, shell and four CPUs (acc2). 249196d69a adds the issue's text only.

**Text conflict expected:** `issues/README.md`, the row after 100004-KRN-0306, against the chain's request. Keep both.
