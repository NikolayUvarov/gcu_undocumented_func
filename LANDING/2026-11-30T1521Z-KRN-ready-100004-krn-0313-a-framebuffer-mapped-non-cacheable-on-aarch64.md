# KRN ready: 100004-KRN-0313, aarch64 maps a framebuffer's user pages Normal non-cacheable

**Ready:** `claude/100004-KRN-0313-framebuffer-non-cacheable` 5c79cac276

**From:** KRN · **Issues:** 100004-KRN-0313 (advances; the H5's picture is MOB's run), for MOB's ask `KRN/2026-11-30T1433Z-MOB-…`

**What it does:**
- **The mapping:** `mmu::write_combining` on aarch64 gives Normal non-cacheable (MAIR attribute 2), Linux's write-combining on arm64. Before, it gave write-back.
- **What takes it:** the boot screen's memory, and an MMIO range inside the screen's BAR.
- **What stays as it was:**
  - other MMIO is Device memory;
  - DMA regions are as 100004-KRN-0304 maps them;
  - the kernel's own alias of the framebuffer stays write-back. The kernel writes its text back to memory each time and never reads it.
- **Records:** the aarch64 TCB notes and `docs/api`.
- **Why:** on the H5, DE2 reads DRAM past the CPU's caches, so the compositor's writes reached the screen only as lines were evicted.

**Tested, in this session's container (QEMU under TCG):**
- The aarch64 build of the branch passed.
- The `normal` and `devicetree` suites passed, 12 PASS lines:
  - the `normal` suite's pixel checks read what the compositor wrote through the new mapping;
  - in `devicetree`, the console channel, the headless board and DMA not coherent all passed.
- TCG keeps no caches, so this shows the mapping works, not the H5's picture.
- x86 is unchanged: its `write_combining` was not touched.
- **In `fast-test`:** e9bd50f8d6, for MOB's H5 run.
