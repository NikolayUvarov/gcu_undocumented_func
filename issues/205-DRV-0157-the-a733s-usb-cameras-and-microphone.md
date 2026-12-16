# 205-DRV-0157 — the A733's USB cameras and microphone on its EHCIs

**Type:** driver qualification (`usb_host`, `video_gw`) · **Owner:** `DRV` (the Claude session's) · **Priority:** P1 (the recorder request) · **Status:** open (2026-12-16: an autorun still and 10 s video prepared for trial 17; nothing run on the board) · **Blocked by:** a board trial; the recorder demo reserves the cameras under Ubuntu · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** H / 205 · **Constitution:** MC-11.4, MC-12.1, MC-12.3

## Problem

`requests-DRV.md`, "A733 recorder camera and microphone paths (2026-12-14)", items 1 and 2. They cover UVC and UAC
through `usb_host` and `video_gw`, one stream first, then concurrency and fair delivery.

In the code today:
- `usb_host/src/ehci.rs` runs one isochronous IN stream per controller, through iTDs.
- EHCI refuses `bulk_stream`.
- `video_gw` serves UVC.

The C615 (046d:082c, behind the Terminus hub on EHCI1) has video (0x81) and a microphone (0x86) on isochronous IN
endpoints. The two GDZS cameras are bulk.

## Plan

1. **Trial 17.** `autorun.msh` takes one still and 10 s of video from camera 0 with the shared `camera` program. The
   log names the camera, its mode, the frames and the file sizes; 205-DRV-0138 needs the C615's line too.
2. **Drops.** Measured per stream, from the gateway's counters. Then the C615's microphone alone, then with its video.
3. **Unplug and recovery,** with the maintainer's hands, batched.
4. **The recorder request's** concurrency, fair-delivery and video-contract items, numbered further as they start.

## Acceptance criteria

- [ ] On this board (MC-12.1), one camera stream with its frames and drops counted, and a still that decodes.
- [ ] Unplug and replug of a streaming camera, after which the stream comes back, or is refused with a reason.
- [ ] The C615's microphone captured once, alone.

## Related

[205-DRV-0138](205-DRV-0138-the-a733s-ehci-registers-and-split-transactions.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), 205-APP-0195, [205-DRV-0156](205-DRV-0156-the-a733s-es8389-audio-over-i2s4.md).
