# 205-KRN-0477 — The A733's video engine from `init`

**Type:** init (aarch64), handoff · **Owner:** `KRN`; written by `DRV` at KRN's word (2026-12-31), KRN reviews · **Priority:** P2 · **Status:** in progress (2026-12-31): written and shown on the A733; the whole suites are left · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-3.1, MC-3.3, MC-3.12, MC-12.3, MC-12.4

## Problem

[205-DRV-0186](205-DRV-0186-the-a733s-video-engine-decodes-jpeg.md) has a service for the A733's video engine, `sunxi_ve`, and its client in `video_gw`. On the board it ran only on a bench build that started it in the NPU's place. It needs a power domain, a reset, two clocks and three shared gates switched, one page of a node, a line and memory, and none of that is a service's to take.

## Decided (KRN, 2026-12-31)

`common/a733_ve.rs` with its host tests; the first page only; the pool below 4 GiB, and none where the device tree has no such node; a place among the boot services; one client.

## Plan

1. **The binding** (`common/a733_ve.rs`): the board's exact tuple, else nothing is written or lent. The PCK-600 and R_CCU stay with `init`, as for the NPU.
2. **The start:** `init` powers, resets and clocks the engine by a checked list, each write read back, and lends:
   - the decoder's page. The node's pages hold the encoder's too, a node of its own, so they are taken whole and one is lent;
   - the line, SPI 49. Without it the service polls;
   - a pool of 5 MiB;
   - its endpoint. Badge 1 is served, and `video_gw` alone holds it.

   A grant that fails switches the engine off again.
3. **The stop,** before a restart or a power-off: through the page `init` keeps, as it has no platform privilege after READY. The picture in work is waited for, since a reset under it hung the whole board ([hwdocs/a733-ve.md](../hwdocs/a733-ve.md)). A stop that does not take keeps the pool and starts nothing.
4. **A boot image:** `sunxi_ve` after `i2c_hid`, last before the shell: 73 images, `BootInfo` 1720 bytes. The handoff becomes 65, on top of `i2c_hid`'s 63 (100006-KRN-0417, whose branch this one holds since 2026-12-31). 64 is what this branch and the engine's bench images were numbered before that merge, with 72 images; 61 and 62 are written by bench branches of the POCO C40. No loader of theirs may pass for this one.
5. **`video_gw`:**
   - Its USB client was in slot 3, where its `vfs_server` client is as well, and the last grant wins. So with a USB controller in the machine `video/synthetic` was never found. The USB client moves to slot 8.
   - 48 MiB in place of the default 16: on image AP the fourth camera did not open at 1280×720.

`data/services.txt` may turn the service off. A safe start does not leave it out: it leaves out `video_gw`, without which the engine gets no work.

## Trust

The engine reads and writes the physical addresses its registers name, as the firmware left its IOMMU. So `sunxi_ve` is in the TCB for memory on this board, whenever it runs, and no isolation from it is claimed ([docs/profile/aarch64/tcb.md](../docs/profile/aarch64/tcb.md)).

## Acceptance criteria

- [x] On the host: another tuple is refused; the steps in the vendor's order; a failed step undoes what came before it; the stop on a model engine that fails if it is reset under a picture (`tests/a733_ve_host.rs`); the boot order and the handoff (`tests/boot_abi_host.rs`, `tests/services_host.rs`).
- [x] In QEMU, which has no such engine: `sunxi_ve` not started, `NO DEVICE`; `video/synthetic` served beside a USB controller (`cameras`), which fails with the client back in slot 3. Run on x32 on 2026-12-31 at 29c686e7f8 (x86_64, QEMU under TCG): `normal` and `cameras` pass; with `SLOT_VIDEO` set back to 3 and nothing else changed, `cameras` fails: `[VIDEO] NO CAMERA ON USB NOW` where the synthetic source should be named.
- [x] On the A733: the engine started by `init` from its own boot image; restarted and killed while a camera streams, with the pictures going on; four cameras at 1280×720 at once. Images AR and AS, [below](#on-the-a733-2026-12-31).
- [ ] The whole suites on both architectures.
- [x] `docs/api` and `docs/profile` name the handoff, the grants and the trust.

## On the A733, 2026-12-31

- **Started by `init`** from its own boot image, with the line and the pool; the first picture at once (images AR, AT, AS).
- **Stopped under a stream** (AR): `svc restart sunxi_ve` found a picture in work, which ended after 2 ms, and the stream went on. With the service stopped the camera's pictures were decoded by the CPU, 78 ms each, and by the engine again once it was started.
- **Killed 1076 times** under the streams of four cameras, about 154 times in the 50 s of each of seven rounds (AS, KRN's request):

| What the stop found | Kills |
|---|---|
| no picture in work | 921 |
| a picture in work, which ended by itself in 1 to 8 ms | 153 |
| a picture still in work after 100 ms, taken for stuck and reset | 2 |

  - No kill hung the board, none left the engine running, and the service was back each time. The next picture decoded as usual after the two resets as well. What those two pictures were is not known; a damaged one may never end ([hwdocs/a733-ve.md](../hwdocs/a733-ve.md)).
  - The streams went on through all of it: 7520 pictures decoded, 7130 by the engine and 390 by the CPU where the engine failed.
  - The bench build let the service restart without the limit of three in a minute, which stays in the real one: a service that ends that often is quarantined and started again after a cool-down, and the CPU decodes meanwhile.

## Related

[205-DRV-0186](205-DRV-0186-the-a733s-video-engine-decodes-jpeg.md), [205-KRN-0476](205-KRN-0476-a-dma-capability-mapped-cached.md), [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md)
