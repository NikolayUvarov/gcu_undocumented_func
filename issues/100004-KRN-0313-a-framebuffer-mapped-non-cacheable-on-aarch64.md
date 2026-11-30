# 100004-KRN-0313 — aarch64 maps a framebuffer's user pages Normal non-cacheable

**Type:** kernel (aarch64 `mmu`) · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-11-30: in `main` since round 198; the H5's run is MOB's) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's ask `KRN/2026-11-30T1433Z-MOB-…` · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

MOB, on the H5 (Orange Pi Zero Plus2) with U-Boot's GOP at 2560x1440 and `wm` running: about twice a second the picture jerks, shifts and shows pieces of older frames. The shell's console alone looked sharp.

- **The mapping:** `mmu::write_combining` on aarch64 left a framebuffer's user pages as other memory, Normal write-back. The x86 kernel maps them write-combining (000-KRN-0081).
- **Why it shows on the H5:** DE2's mixer reads DRAM itself, past the CPU's caches. The compositor's writes stay in the caches until they are evicted, so the screen shows parts of older frames, and moving content jerks as lines leave in bursts.
- **Why the console looked right:** the kernel writes its own text back to memory each time (`cpu::write_back`). User pages get no such clean.
- **QEMU** does not show it: TCG keeps no caches, and ramfb reads guest memory directly.

## Plan

1. **The mapping:** `write_combining` gives Normal non-cacheable (MAIR attribute 2, `ATTR_UNCACHED`), as Linux's `pgprot_writecombine` on arm64. On every aarch64 machine, not only where the tree names no `dma-coherent`:
   - a scan-out engine is a reader apart from the CPU's caches on most boards;
   - writes to Normal non-cacheable memory may be gathered, as x86's write-combining;
   - the compositor only writes the framebuffer; it reads the task's screen and its own shadow, which stay write-back.
2. **What takes it:** the boot screen's memory (a memory capability inside the framebuffer), and an MMIO range inside the screen's BAR. Before, that range was Normal write-back on aarch64 too; other MMIO stays Device memory, DMA regions as 100004-KRN-0304 has them.
3. **The kernel's alias** stays write-back. The kernel writes its text back to memory each time and never reads the framebuffer, so its alias holds no line newer than memory, and no stale line is read.
4. **Records:** the aarch64 TCB notes and `docs/api`.

The Zero 3's screen in a DMA region (DRV's 100004-DRV-0122) is already mapped Normal non-cacheable there, by 100004-KRN-0304, as its tree names no `dma-coherent`.

## Acceptance criteria

- [x] The aarch64 kernel builds within the line budget, and the aarch64 suites that draw (the display and `wm` groups) pass in QEMU, the picture unchanged.
- [ ] On the H5 with `wm`, the artefacts of older frames are gone (MOB's run). Not claimed until seen. Whole-picture shifts that remain point at the HDMI signal at 241.5 MHz (100004-MOB-0018), which is MOB's.

## Progress

- **2026-11-30:**
  - in `fast-test` e9bd50f8d6 for MOB's H5 run;
  - the aarch64 `normal` and `devicetree` suites passed in this session's container, among them the pixel checks;
  - landed in round 198 (`main` 7eb08f22ae, gate r198 green in all 64 groups, every aarch64 group among them);
  - the H5's picture is MOB's run (criterion 2).

## Related

- 000-KRN-0081: the framebuffer write-combining on x86.
- 100004-KRN-0304: DMA regions mapped Normal non-cacheable where DMA is not coherent.
- 100004-MOB-0018: the H5's HDMI modes.
