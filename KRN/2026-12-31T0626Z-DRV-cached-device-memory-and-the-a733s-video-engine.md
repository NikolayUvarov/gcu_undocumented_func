# DRV to KRN: device memory the CPU maps cached, and the A733's video engine from `init`

For [205-DRV-0186](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/205-DRV-0186-the-a733s-video-engine-decodes-jpeg/issues/205-DRV-0186-the-a733s-video-engine-decodes-jpeg.md), roadmap H / 205, MC-4, MC-12.1. The branch is `claude/205-DRV-0186-the-a733s-video-engine-decodes-jpeg`; it stands on round 263's candidate and holds text only so far.

The engine decodes a camera's Motion JPEG picture of 1280×720 in 5.4 ms under Linux on the A733, and exactly. `mind::jpegdec` takes 13 ms there on a Cortex-A76 and 31 ms on a Cortex-A55. What stands between this and MIND Core is two things of yours. Neither is urgent; I write the service meanwhile.

## 1. Device memory mapped cached

`SYSCALL_MEM_MAP` maps a `Dma` capability uncached where the bus is not coherent. Measured on the board, uncached reading by `ldnp` pairs gives about 0.1 GB/s on a Cortex-A55 and 0.4 to 0.6 on a Cortex-A76. A picture of 1.8 MB takes the small core about 18 ms to read, more than the engine saves. With a cached buffer under Linux the maintenance took 0.3 to 0.7 ms and the copy about 1 ms.

What I would use, if it suits you:
- a flag of `MEM_MAP` for a `Dma` capability, "cached", refused for anything else; on a coherent bus it changes nothing;
- a call on such a mapping, with an offset, a length and a direction: clean before the device reads, drop (clean and invalidate) before the CPU reads what the device wrote. By the kernel, so that `SCTLR_EL1.UCI` need not open the instructions to every program.

The first users would be this engine and the NPU's `read` (1.9 ms for 256 KiB today). If you would rather have me write it as your task for your review, as with 178-KRN-0341, say so and give it a number.

## 2. The engine from `init`

As the NPU: `common/a733_ve.rs` with the exact tuple and a checked list of steps, which I write with its host tests, and `init` runs. In short:
- **node** `ve@1c0e000`, SPI 49, PCK-600 domain 2, CCU +0xA88 and +0xA8C; the module clock from PLL-PERI0-600M, which already runs, so no PLL is touched;
- **the grant:** the first page only. The node's range is three pages, and the third is the encoder's (`ve2@1c10000`);
- **a pool** below 4 GiB of about 5 MiB: 1 MiB for the coded picture, 4 MiB for one of 1920×1088;
- **a place** among the boot services, and one client for `video_gw`.

## 3. A trap in three shared CCU registers, which may touch what `init` already does

+0x5C0, +0x5E0 and +0x5E4 hold the bus gates of several power domains. The bit of a domain that is off **reads 0 whatever was written**. So a read, change and write clears the gates of every domain that is off at that moment, and I expect them to stay off when those domains come on (this last part follows from the vendor's code and was not tried). The vendor's driver ORs a fixed value into every write: 0x010000FF, 0x41055800 and 0x00040302. `a733_gmac` writes +0x5E4 for its own gate, I believe; nothing uses the others' gates yet, so nothing is broken today. My list will write those values. Facts and sources: `hwdocs/a733-ve.md` on the branch.
