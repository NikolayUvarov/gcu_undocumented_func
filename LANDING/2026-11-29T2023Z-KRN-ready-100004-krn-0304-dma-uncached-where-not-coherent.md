# KRN ready: 100004-KRN-0304, DMA regions mapped uncached on a device-tree board with no `dma-coherent`

**Ready:** `claude/100004-KRN-0304-dma-uncached-where-not-coherent` 2f32badd43

**From:** KRN · **Issue:** 100004-KRN-0304 (advances: criteria 1, 2 and 4 met; a board's transfer left to DRV and MOB) · **For:** DRV's 100004-DRV-0067

**What it does:**
- A device tree with no `dma-coherent` anywhere (all three Allwinner boards' trees) marks DMA not coherent.
- There, a DMA region is mapped Normal non-cacheable for its task (MAIR attribute 2).
- After zeroing a region, the kernel writes back and drops its own cached alias of it (`DC CIVAC`).
- QEMU's `virt` and x86 are unchanged.

**Tested on the Effector machines:**
- host tests, `fdt_host` among them (b9f73e1669, x32-2);
- aarch64 programs, shell and four CPUs, whose devicetree suite boots `virt`'s tree with `dma-coherent` renamed and reads `kernel.elf` back through the uncached region with the host's SHA-256 (aa62c88fb2, x32-2);
- x86 boot, display, shell, memory, clock (aa62c88fb2, i9).

2f32badd43 adds the issue's text only. No ABI change. Kernel budget: 8545 of 8580 alone.
