# 100004-KRN-0304 — DMA regions mapped uncached on a device-tree board whose DMA is not coherent

**Type:** kernel (aarch64 `mmu`) · **Owner:** `KRN` (`PRT`) · **Priority:** P2 · **Status:** open (2026-11-29) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0067 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

DRV asked on 2026-11-29 (point 3 of the message named in [100004-KRN-0302](100004-KRN-0302-init-starts-usb-host-for-an-ehci-alone.md)).

The aarch64 kernel maps every DMA region write-back cacheable for its task (`mmu::leaf`, MAIR attribute 1). QEMU's `virt` is coherent: its tree marks its PCI host `dma-coherent`, and AAVMF's ACPI says so too.

None of the boards' trees (`tests/data/fdt/`: H5, H618, A64) has `dma-coherent` anywhere. A controller there reads and writes RAM past the CPU's caches. A descriptor the driver wrote can sit in a cache line the EHCI never sees, and data the EHCI wrote can be hidden by a stale line. The same holds for `sunxi_mmc` if it uses its IDMA.

## Plan

1. **The board decides once at boot.** A device tree with no `dma-coherent` property anywhere marks DMA as not coherent (`board::DMA_COHERENT` false). ACPI and x86 keep it coherent.
2. **Uncached DMA mappings there.** A DMA region's pages are mapped Normal non-cacheable for the task (MAIR attribute 2, `0x44`, already set and unused). Registers stay Device memory, and other memory stays write-back.
3. **The kernel's alias.** The identity map keeps the region cacheable. After the kernel zeroes a region it cleans and invalidates those lines (`DC CIVAC` over the range, then `DSB`), so no dirty line can later be written back over what a device wrote. The kernel does not write a DMA region again after that.
4. **A boot line:** `MIND CORE KERNEL: DMA: NOT COHERENT (NO dma-coherent IN THE TREE): DMA REGIONS MAPPED UNCACHED`.
5. **Not chosen:** EL0 cache maintenance (`SCTLR_EL1.UCI`) would put every driver in charge of each line it shares. An uncached mapping keeps a driver correct without it. The cost is uncached access to descriptors and buffers, which a 480 Mbit/s EHCI does not notice.
6. **Tests:**
   - host test: the three boards' trees mark DMA not coherent, and `virt`'s trees mark it coherent;
   - QEMU aarch64 with a test tree that lacks `dma-coherent`: the boot line, and the USB and block suites pass with uncached regions. TCG does not model caches, so this shows nothing breaks, not that it is coherent;
   - a board's EHCI or `sunxi_mmc` transfer, MOB's and DRV's run, which is the evidence.

## Acceptance criteria

- [ ] Device-tree boards without `dma-coherent` map DMA regions Normal non-cacheable, and the kernel's alias is cleaned after zeroing; everything else is unchanged.
- [ ] Host test and the QEMU case above pass; every suite that boots passes.
- [ ] A transfer on a board's EHCI or SD card reads back what was written (MOB's and DRV's run). Not claimed until seen.
- [ ] `docs/profile` (aarch64 TCB and the boards' profiles) names the mapping and the alias rule.

## Related

[100004-KRN-0302](100004-KRN-0302-init-starts-usb-host-for-an-ehci-alone.md), [100004-KRN-0303](100004-KRN-0303-a-usb-blocks-shared-page-lent-whole.md), 100004-KRN-0299 (`sunxi_mmc`).
