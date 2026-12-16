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

## What is attached, 2026-12-16 05:2x UTC

Read on Ubuntu without opening any device: `lsusb -t`, sysfs, and the cached descriptors.

- **EHCI1 (bus 3), behind the Terminus 1a40:0101 hub.** One MacroSilicon 534d:2109 "USB Video", an HDMI capture
  device:
  - UVC with MJPEG and YUY2, eleven sizes up to 1920x1080, from 60 down to 10 frames per second;
  - video on isochronous EP 0x83, alternate settings 1 to 3 (1x800, 2x1024, 3x1024 bytes);
  - audio on isochronous EP 0x82, interface 3;
  - a HID interface.

  The recorder demo uses it.
- **Not attached now:** no C615 (046d:082c), no GDZS camera, and no Logitech receiver (046d:c534).
- **The second USB 2.0 port (bus 6, OHCI, full speed):** a CH340 (1a86:7523).
- **The DWC3/xHCI:** nothing.

`usb_host/src/ehci.rs` takes high-bandwidth isochronous packets (mult 1 to 3) in its iTD ring. Whether the 534d:2109's
3x1024 alternate setting streams through it on this board is untested.

The [HUMAN notice](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/internal-dev-messages/ALL/2026-12-14T2124Z-HUMAN-a733-recorder-work-and-demo-window.md)
reserves the board for the Linux demonstration. Hardware windows are arranged through MOB's coordinator, with the
cameras left running under Ubuntu. The order asked:
1. one camera first;
2. then three cameras;
3. then the C615's audio.

## Plan

1. **The shared bench window.** The optional `autorun.msh` (`~/.local/share/mind-bench/a733-wifi-trial/`, put on the
   written disk, never in the image) takes camera 0's still and 10 s of video, and stills from cameras 1 and 2 where
   they exist. The log names each camera, its mode, the frames and the file sizes. 205-DRV-0138 needs the C615's line
   too, once it is attached.
2. **Drops.** Measured per stream, from the gateway's counters. Then the C615's microphone alone, then with its video.
3. **Unplug and recovery,** with the maintainer's hands, batched.
4. **The recorder request's** concurrency, fair-delivery and video-contract items, numbered further as they start.

## Acceptance criteria

- [ ] On this board (MC-12.1), one camera stream with its frames and drops counted, and a still that decodes.
- [ ] Unplug and replug of a streaming camera, after which the stream comes back, or is refused with a reason.
- [ ] The C615's microphone captured once, alone.

## Related

[205-DRV-0138](205-DRV-0138-the-a733s-ehci-registers-and-split-transactions.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), 205-APP-0195, [205-DRV-0156](205-DRV-0156-the-a733s-es8389-audio-over-i2s4.md).
