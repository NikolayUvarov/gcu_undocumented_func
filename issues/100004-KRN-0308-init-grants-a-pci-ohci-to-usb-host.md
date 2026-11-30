# 100004-KRN-0308 — `init` grants a PCI OHCI to `usb_host`, and the `ohci` suite runs in CI

**Type:** init · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0067 · **Constitution:** MC-3.1, MC-3.3, MC-12.1

## Problem

DRV's 100004-DRV-0067 phase 2 gives `usb_host` an OHCI driver. On the Allwinner boards the OHCI is the EHCI's companion in the same lent page.

A PCI OHCI (class 0C:03:10) is driven on its own, from `mind::usb::OHCI`'s slots:
- its register window (BAR0) in slot 13;
- its DMA region in slot 14, `mind::usb::OHCI_DMA_BYTES` (96 KiB).

`init` filled neither. So DRV's QEMU `ohci` suite, which runs `pci-ohci` alone and as `ich9-usb-ehci1`'s companion, was in no CI group. DRV asked in `KRN/2026-11-29T2250Z-DRV-…`, point 2.

## Plan

1. **`init`'s `usb_host` arm:**
   - for each PCI OHCI in PCI order, up to `mind::usb::OHCI`'s length (one), its BAR0 and its own DMA region in those slots, as for an EHCI;
   - a BAR it cannot grant is named on its log: `[INIT] OHCI n: REGISTERS AT … NOT GRANTED (…)`;
   - `usb_host` starts when a PCI OHCI is the only USB controller.
2. **The `ohci` suite** joins "x86: keys, shell, tools" and "aarch64: programs, shell and four CPUs", beside `ehci`.
3. **README:** `usb_host`'s row and the services that start only on their device.

**Not in this task:**
- **Restarts.** When `usb_host` restarts, `init` stops only the xHCIs it recorded before clearing the DMA regions. A PCI OHCI is left running then, as a PCI EHCI is.
- **A second OHCI** waits for a second pair of slots in `mind::usb::OHCI`.

## Acceptance criteria

- [ ] The `ohci` suite passes on x86 and aarch64, on the machines.
- [ ] Both groups it joins pass.
- [ ] Every suite that boots passes: no machine without a PCI OHCI changes.

## Related

- 100004-DRV-0067: `usb_host`'s OHCI.
- 100004-KRN-0302: an EHCI alone.
- 213-KRN-0099: a second xHCI, the same shape.
