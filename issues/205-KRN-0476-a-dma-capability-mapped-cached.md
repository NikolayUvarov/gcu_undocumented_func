# 205-KRN-0476 — A DMA region mapped cached, and a call that keeps the CPU and the device in step

**Type:** kernel, ABI · **Owner:** `KRN`; written by `DRV` at KRN's word (2026-12-31), KRN reviews · **Priority:** P2 · **Status:** in progress (2026-12-31): written and shown on the A733; the whole suites are left · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-3.3, MC-12.4, MC-12.7

## Problem

Where the bus is not coherent (the A733, the H5, the H616, the JR510) the kernel maps a driver's DMA region uncached. That is right for rings and registers, and slow for much data that a device writes and the driver reads. On the A733 a picture of 1280×720 from the video engine (1.8 MB) takes about 15 ms to read and turn into pixels, twice the engine's own time; from cached memory the maintenance takes 0.3 to 0.7 ms and the copy about 1 ms ([hwdocs/a733-ve.md](../hwdocs/a733-ve.md)). A program cannot do the maintenance itself: `SCTLR_EL1.UCI` is off, and it stays off.

DRV asked for it on 2026-12-31 for [205-DRV-0186](205-DRV-0186-the-a733s-video-engine-decodes-jpeg.md); KRN decided its shape the same day.

## Decided (KRN, 2026-12-31)

- **`MEM_MAP_CACHED`** (2) in `arg2` of `MEM_MAP`: for a DMA capability alone, `ERR_INVALID` for any other and with `MEM_MAP_PRIVATE`. On a coherent bus it changes nothing.
- **`DMA_SYNC`** (76): an address, a length and a direction. The range lies in one mapping of the caller's own made with the flag, else `ERR_INVALID`; so the task's heap records how a mapping was made. The kernel works on its own alias of the memory, so nothing rests on the caller's page tables.
- **At most 256 KiB a call,** as the kernel is not left meanwhile; `libmind` goes over a longer range.
- **No invalidation without a write-back,** in either direction.
- **Two drops, not one.** Before a device *writes* into the buffer the range is dropped too: a line left dirty from earlier use would be written over what the device wrote. After the device is done it is dropped again, since the CPU may have fetched lines by itself in between.

## Plan

1. **Kernel:** `Caching::Maintained`, mapped as memory, is the record; `Heap::maintained` finds the kernel's address of a range; the call writes back, or writes back and drops.
2. **`libmind`:** `Dma::map_cached`, `to_device`, `from_device`. Both do nothing for a region mapped by `map`, so a driver is written once.
3. **`init`** clears a driver's region before its restart through a cached mapping and then drops it. A line that the last instance left dirty would else be written over what the next one's device writes, and a clean one be read by it.
4. **`sunxi_ve`** maps its pool cached.
5. **Tests:** the heap's record on the host; a test driver in `usb_host`'s place (`tests/dma_stub`, the suite `dma`) on both architectures.

## Acceptance criteria

- [x] On the host: only a mapping made with the flag is found, only within its bounds, and not after its capability was revoked (`tests/runtime.rs`).
- [ ] In QEMU on x86 and aarch64: the flag refused for registers, memory, an empty slot and beside other flags; the call refused for the plain mapping, memory of the caller's own, its image, registers, a range that leaves the mapping, no bytes, more than 256 KiB, another direction, and once the mapping is gone.
  The first run (aarch64, f5df67e8e7, 2026-12-31) had each of these as it should be and failed all the same: `tests/dma_stub` answered none of `usb_host`'s callers, `usb_storage` waited for its claim, `vfs_server` for `usb_storage`, and the machine never reached its prompt. The stub now answers as a host with nothing plugged in.
- [x] On the A733: the engine's pictures as `mind::jpegdec`'s through the cached pool, and as the control the same with the drops left out, which must differ. QEMU's processors have no caches, so its suites say nothing of this (MC-12.1). Images AR, AT, AS and AU, [below](#on-the-a733-2026-12-31).
- [x] The time of a picture on the A733 before and after: 1280×720 as pixels in about 12 ms with the cached pool, 22 to 24 ms without it (image AP).
- [ ] The whole suites on both architectures.
- [x] `docs/api` and `docs/profile` name the flag, the call and who may use them.

## On the A733, 2026-12-31

Bench builds of this branch on the Orange Pi 4 Pro (six Cortex-A55, two Cortex-A76), the clocks as `init` leaves them; the rows AR, AT, AS and AU of [the board's page](../docs/boards/orangepi4pro-a733-bringup.md).

**The pictures.** Pictures of four USB cameras, every second to every fifteenth, were decoded in software too. 3108 pictures were compared. 3107 of them part from the software's by at most 3 of 255 in any colour. One, of image AT (camera 0, 1280 by 720, 213 752 bytes), parts by at most 36 on 325 869 of its 921 600 dots, and the software decoder found no fault in its data. Image AU then took the same camera alone for five times a minute and compared every second picture, 1331 in all, with its tables changing from picture to picture; none parted by more than 3, so the engine's second try on a picture that parts, which the image was made to log, was never needed. The cause of the one is not known: neither the engine nor the picture's data is cleared.

**The control.** Every 16th picture was started without its drop and read once before the drop after it. Of 28 800 cache lines of a picture, some then read otherwise than after the drop in 129 of 154 such pictures, at most 297 lines in one. So the CPU does hold old lines of the pool, and `from_device` takes them away. An earlier control (AR) saw none and could not have: `start` had dropped the region as well.

**How long one call holds the scheduler's lock** (KRN's question of 2026-12-31): 256 KiB, the most there is, 200 calls by each of eight threads, one after another. Microseconds; the median is of all threads on that kind of core.

| Range | Cortex-A55: least, median, 95% | Cortex-A76: least, median, 95% |
|---|---|---|
| to the device, every line dirty | 34, 35 to 39, 36 to 99 | 40, 42, 43 to 58 |
| from the device, every line dirty | 34, 35 to 38, 37 to 262 | 33, 34, 34 to 61 |
| to the device, no line dirty | 24, 26 to 29, 29 to 66 | 14, 15, 19 to 39 |
| from the device, no line dirty | 18, 18 to 21, 20 to 58 | 9, 9, 11 to 36 |

The longest single calls were 0.1 to 10.5 ms. They hold what else happened between two readings of the clock, the wait for the lock and other programs' turns, so they are no measure of the call itself.

## Related

[205-DRV-0186](205-DRV-0186-the-a733s-video-engine-decodes-jpeg.md), [205-KRN-0477](205-KRN-0477-the-a733s-video-engine-from-init.md), [100004-KRN-0304](../issues-done/100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.done)
