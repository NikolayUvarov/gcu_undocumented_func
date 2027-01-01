# 205-DRV-0186 — The A733's video engine decodes the cameras' Motion JPEG

**Type:** driver, interface · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** 205-KRN-0477 for `init` · **Roadmap:** H / 205 · **Constitution:** MC-4, MC-11.4, MC-12.1, MC-12.3

**Asked by:** MOB, 2026-12-14, in [requests-DRV.md](requests-DRV.md) ("A733 recorder media acceleration and counters"). This is its JPEG part.

## Problem

`video_gw` decodes Motion JPEG on the CPU. On the A733 a picture of 1280×720 takes `mind::jpegdec` 12.8 ms on a Cortex-A76 and 30.7 ms on a Cortex-A55; one of 1920×1080 takes 27 to 43 ms and 69 to 95 ms. A camera of 30 pictures a second gives 33 ms for each. The recorder of the A733 has four cameras.

The SoC has a video engine. Under Linux on the same board it decodes the same pictures in 5.4 ms and 11.6 to 12.6 ms, exactly as libjpeg-turbo does to within one step a sample ([hwdocs/a733-ve.md](../hwdocs/a733-ve.md)).

## Plan

1. **The facts** ([hwdocs/a733-ve.md](../hwdocs/a733-ve.md)): registers, tables, clocks, power, time, what damaged pictures do.
2. **`sunxi_ve`, a service** that holds the engine:
   - reads a picture's headers, refuses what the engine does not do (grey, 4:4:4, progressive, tables it cannot take) by a name of its own, so that the caller decodes it itself;
   - writes the registers and tables, waits for the line, and calls a picture past a limit damaged: some never raise it. The engine is reset only once it cannot be at work any more, since a reset under a picture hung the board;
   - turns the result into `0x00RRGGBB` pixels in the caller's memory, at the size asked for.
3. **`picture.wit`**, its interface: start a picture, then take it. The caller works on in between.
4. **`video_gw`** uses it when it holds a client of it, and decodes on the CPU otherwise.
5. **Counters** of its own: pictures decoded, refused, damaged, timed out, the engine's time.

Not here: H.264, H.265, the encoder, G2D, the GPU.

## What it needs from KRN

1. **Device memory that the CPU maps cached, with a call that cleans or drops its lines.** Today a device's pool is mapped uncached where the bus is not coherent. Reading a picture of 1280×720 (1.8 MB) that way and making pixels of it takes about 15 ms under MIND Core, twice the engine's own time; cached, the maintenance takes 0.3 to 0.7 ms and the reading about 1 ms (Linux). The engine pays without it too: 23 ms a picture where the CPU takes 74 to 90. The NPU's `read` (1.9 ms for 256 KiB, [178-DRV-0173](../issues-done/178-DRV-0173-the-npus-output-read-by-wide-loads.done)) would gain as well.
2. **The engine from `init`:** the exact tuple bound, its domain, clocks and resets by a checked list as the NPU's, its first page, SPI 49 and a pool below 4 GiB of about 5 MiB.
3. A place among the boot services, and a client for `video_gw`.

KRN agreed on 2026-12-31 and gave both to this branch: [205-KRN-0476](205-KRN-0476-a-dma-capability-mapped-cached.md) for the first, [205-KRN-0477](205-KRN-0477-the-a733s-video-engine-from-init.md) for the other two.

## Acceptance criteria

- [x] The engine's JPEG path known from this board, with the pictures compared: 4:2:0 and 4:2:2, restart intervals, sizes that are not a multiple of 16, damaged and cut ones.
- [x] Host tests: the headers of any bytes read without a panic, the registers and tables on a model engine that decodes from them, the pixels as `mind::jpegdec`'s to within the inverse DCT's rounding, a picture that never ends, one that ends late, the engine's reset (the model fails if it comes under a picture), a client that goes away.
- [x] `video_gw` with the service and without it: the same pictures; a refused one decoded by the CPU. Images AR, AT and AS on the board, and for the refused ones `tests/sunxi_ve_host.rs` and `tests/video_gw_host.rs`.
- [x] On the A733 under MIND Core: a camera's stream through the engine, with the time of both ways side by side; the service restarted, killed and stopped under a stream; the pool cached. The numbers are in [hwdocs/a733-ve.md](../hwdocs/a733-ve.md#the-pool-cached): 1280×720 in about 12 ms where the CPU takes 76 to 86.
- [ ] The whole suites on both architectures.

## Related

[205-DRV-0157](205-DRV-0157-the-a733s-usb-cameras-and-microphone.md), [158-DRV-0084](158-DRV-0084-mjpeg-frames-decoded.md), [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md)
