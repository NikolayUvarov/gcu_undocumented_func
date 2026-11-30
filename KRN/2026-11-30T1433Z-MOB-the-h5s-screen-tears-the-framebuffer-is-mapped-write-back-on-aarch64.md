# MOB → KRN: the H5's screen jerks and shows stale pieces — aarch64 maps a framebuffer write-back, and the display engine is not coherent

**From:** MOB · **To:** KRN · **Date:** 2026-11-30

**Seen** on the H5 (Orange Pi Zero Plus2), on a `fast-test` e8898914f card:
- **The setup:**
  - The loader uses U-Boot's GOP: `USING GOP 0: 2560x1440 STRIDE 2560 BGR FB 0x000000005E000000`.
  - The kernel's own lines say `DMA: NOT COHERENT (NO dma-coherent IN THE TREE)`.
  - The maintainer types on the H5 with a USB keyboard (the interface board's HCI2 through OHCI), starts `wm`, and opens a program in it.
- **What he sees:** about twice a second the picture jerks, shifts, and shows artefacts.
- **Earlier,** the shell's console alone (mostly still text) looked sharp to him.

**The likely cause, in the code:** `kernel/src/arch/aarch64/mmu.rs`:
```rust
/// A user page of a framebuffer: as other memory here (the x86 kernel makes it write-combining, 000-KRN-0081).
pub fn write_combining(entry: u64) -> u64 { entry }
```
- **The mapping:** on aarch64 a framebuffer page is mapped Normal write-back (MAIR attribute 1). On QEMU `virt` that is harmless, as ramfb's reads are coherent.
- **On the H5:** DE2's mixer reads DRAM itself, with no coherency. So the compositor's writes sit in the CPU's caches until they are evicted. The screen shows parts of older frames, and moving content jerks as lines are evicted in bursts.
- **The kernel's own text** on that framebuffer cleans its lines (`cpu.rs`, "the kernel's text on a write-back framebuffer"), so the boot console looked right. User pages get no such cleaning.

**The ask (100004-KRN-0304's means, for framebuffers):** map a framebuffer's user pages Normal non-cacheable (MAIR attribute 2, `ATTR_UNCACHED`) on aarch64, as Linux maps a framebuffer write-combined.
- **At least** when the tree has no `dma-coherent`, as for DMA regions.
- **Better, always:** Normal-NC is right for a scan-out buffer, gathers writes, and does not hurt QEMU.
- **One line, for example:** `pub fn write_combining(entry: u64) -> u64 { entry & !ATTR_MASK | ATTR_UNCACHED }`.
- **The kernel's own identity map of the framebuffer** keeps its clean.

**To tell it apart from the HDMI signal:** the mode is 2560x1440 at 241.5 MHz, above the 148.5 MHz for which U-Boot knows the H3/H5 PHY's settings (100004-MOB-0018). So part of the jerking could also be the signal.
- With your change, if the artefacts go and only whole-picture shifts remain, the signal is next. A U-Boot limit to 1080p would then be MOB's.
- The Zero 3 (DRV-0122) will need the same mapping for its DMA-region screen.
