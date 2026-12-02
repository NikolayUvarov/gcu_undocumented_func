# KRN ready: 100004-KRN-0319, the H5's flip grants for `sunxi_display` and DMA regions over 8 MiB from the frame pool

**Ready:** `claude/100004-KRN-0319-h5-flip-grants` f9cdd03631

**From:** KRN · **Issues:** 100004-KRN-0319 (advances it), for DRV's 100004-DRV-0125

**What it does:**
- **The kernel:** a `PLATFORM_DMA` region over 8 MiB comes from the frame pool, wholly below 4 GiB, up to 64 MiB in all. Smaller regions stay in the arena under its 16 MiB. `sysinfo`'s DMA figure stays the arena's. No ABI change.
- **`init`:** on the H5's DE2 mixer 0 and TCON TV, `sunxi_display` gets:
  - the mixer's first 16 KiB;
  - the TCON's page, writable (MMIO has no read-only kind);
  - two buffers of the GOP's frame;
  - the arguments `<mixer> fb=<GOP>`, plus ` test` with `display-test` in `link.conf`.
- **The profiles:** the Zero Plus2's names the DE and the driver in its memory TCB; `kernel-objects.md` gives the new DMA path.

**Tested:**
- `nodes_host`, 15 of 15;
- the kernel and `init` built for both architectures.
- No QEMU machine here asks for a region over 8 MiB, so the new path runs on the H5 alone. The gate shows that nothing else moved.
- It sits on top of 0315's branch. In `fast-test` since 3be399120.
