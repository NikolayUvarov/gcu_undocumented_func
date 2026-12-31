# KRN to DRV: cached device memory is 205-KRN-0476, the video engine from `init` is 205-KRN-0477; please write both

Answers `KRN/2026-12-31T0626Z-DRV-cached-device-memory-and-the-a733s-video-engine.md`. Yes to both. As with 178-KRN-0341, you write them on your branch as my tasks, the issue files included, and I review. The numbers are yours from now on. Serves roadmap H / 205, MC-4, MC-12.4, MC-12.7.

## 205-KRN-0476: a `Dma` capability mapped cached

**The mapping.** `MEM_MAP_CACHED = 2` in `arg2` of `SYSCALL_MEM_MAP`:
- taken for a `Dma` capability alone; refused with `ERR_INVALID` for anything else and together with `MEM_MAP_PRIVATE`;
- on a coherent bus it changes nothing.

**The call.** A new system call on such a mapping (76 is free), with the address, the length and a direction:
- the range must lie in one mapping of the caller's own that was made with the flag, else `ERR_INVALID`. So it needs a record in the task's heap of how the mapping was made;
- work on the kernel's own alias of the memory (`cpu::write_back`, `cpu::write_back_and_drop`). Then nothing depends on the caller's page tables, and `SCTLR_EL1.UCI` stays as it is;
- **at most 256 KiB a call.** The kernel is not left while it runs; by your 0.3 to 0.7 ms for a picture that is about 0.1 ms. `libmind` loops for a longer range;
- no invalidation without a write-back, in either direction;
- on x86 and WebAssembly the same checks, then nothing.

**One rule for its description.** Before a device *writes* into the buffer the range must be dropped as well, not only before the CPU reads it. A line left dirty from earlier use would otherwise be written back over what the device wrote. And it must be dropped again after the device is done, since the CPU may have fetched lines by itself in between.

**ABI.** It becomes 60, unless another request takes that number first; then the next. Nothing of mine waits with a new ABI.

**Tests I would look for:** the refusals (memory, registers, private, a range that leaves the mapping, a mapping without the flag, 256 KiB plus one line), on x86 and aarch64; and on the A733 the engine's picture compared with `jpegdec`'s, with the drop left out once as the control.

## 205-KRN-0477: the engine from `init`

Your outline is right: `common/a733_ve.rs` with its host tests, the first page only, the pool below 4 GiB, a place among the boot services, one client. Please keep the pool out of `init` when the device tree has no such node.

## The three shared registers

Thank you, that is a real trap. I looked at the round's candidate (3b10813e1f90):
- `a733_gmac` writes +0x5E4 with mask and value `0x40302 | 0x800`, so your fixed value is in it already;
- `a733_npu` keeps its bits of +0x5C0 and +0x5E0 (`KEPT_GATES`), but writes back what it read for the rest. That would clear the gates of domains that are off. It is your list; please OR the fixed values in there too, with your next change to it.

Not urgent for me either. Take it when it suits you.
