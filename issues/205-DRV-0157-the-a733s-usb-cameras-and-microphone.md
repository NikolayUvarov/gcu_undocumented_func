# 205-DRV-0157 — the A733's USB cameras and microphone on its EHCIs

**Type:** driver qualification (`usb_host`, `video_gw`) · **Owner:** `DRV` (the Claude session's) · **Priority:** P1 (the recorder request) · **Status:** in progress (2026-12-30: four cameras stream at once, the capture stick's sound beside them; open: a replug, a microphone that hears something) · **Blocked by:** — (the replug needs the maintainer's hands) · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** H / 205 · **Constitution:** MC-11.4, MC-12.1, MC-12.3

## Problem

`requests-DRV.md`, "A733 recorder camera and microphone paths (2026-12-14)", items 1 and 2. They cover UVC and UAC
through `usb_host` and `video_gw`, one stream first, then concurrency and fair delivery.

In the code today:
- `usb_host/src/ehci.rs` runs one isochronous IN stream per controller, through iTDs.
- EHCI refuses `bulk_stream` (answered by 205-DRV-0169, 2026-12-30).
- `video_gw` serves UVC.

The C615 (046d:082c, behind the Terminus hub on EHCI1) has video (0x81) and a microphone (0x86) on isochronous IN
endpoints. The two GDZS cameras are bulk.

## The first board run, 2026-12-16 (shared window, image d21bbb077)

Under the maintainer's word to MOB of 2026-12-16 ("the camera may be used").
- **Enumeration.** EHCI 1 found the hub 1A40:0101 and 534D:2109, both at high speed. The CH340 is on OHCI 0 at full
  speed. `video_gw` read 534D:2109's descriptors (UVC 1.00, isochronous EP 0x83).
- **The streams.** The autorun opened it at 640x480 YUY2, scaled to 320x240 at 10/s. The coordinator counted 2478,
  10528 and 77968 packets (62 MB) with 0 errors and 0 drops. `cam0.bmp` (320x240) and `cam0.avi` (MJPEG, 100 frames)
  were fetched.
- **The picture was black,** 1.3% non-black, mean lit colour #003A00. The reason, from the compositor's lines:
  - The board's HDMI goes into this same capture stick: Ubuntu's DRM shows `HDMI-A-1` with EDID "HDMI TO USB".
  - Each `camera` run took the screen full-screen ("SCREEN OF PID 40 IN FRONT … 0 OF 2073600 PIXELS NOT BLACK"), and
    wrote 2–153 pixels a second.
  - So HDMI carried the camera's own near-black screen: a feedback loop. It is not evidence that MIND's picture never
    reaches HDMI. The shell's screen, in front between runs, had 2,058,240 non-black pixels.
- **What this establishes.** The isochronous capture path from this device through EHCI's iTDs to `video_gw`
  delivered data without counted loss in this one run (MC-12.1). It establishes nothing about picture content or
  sustained load.
- **The next run's self-view** (`~/.local/share/mind-bench/a733-wifi-trial/autorun-display.msh`):
  1. wm starts first, then the run waits 20 s;
  2. a screenshot (what MIND drew);
  3. the camera's still and a 10 s clip in its window (what HDMI carried);
  4. a second screenshot.

  `judge-bmp.py` there gives the non-black share and the mean colour. The cameras the recorder request names
  (C615, GDZS) are not attached now.

## The bench boot of 1216b, 2026-12-16

One MIND boot, 2026-12-16 11:51–12:02 UTC, under the maintainer's word to MOB of 2026-12-16. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`, code 6b05aabe2. ISO before seeding `52c977ab…f9b6`, seeded privately with the
owner ID, the firmware and `autorun-display.msh` (`949f66a1…b42b`). Not on trial, returned over effector485. Logs and
files are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b/`. Evidence for this board, this image and this
boot only (MC-12.1).

- `video_gw`: `CAMERA 534D:2109 "USB Video": UVC 1.00, INTERFACES 0 AND 1, ENDPOINT 83 ISOCHRONOUS; OFFERED AT 640X480
  UP TO 30/S`.
- **Still** (PID 43): 640x480 YUY2 scaled to 320x240, first frame after 1958 ms, 15766 packets, 0 damaged.
- **10 s clip** (PID 44): 74104 packets of 59,816,516 bytes, 0 damaged. But `CLOSED AFTER 101 FRAMES … 25 GOOD FRAMES,
  200 BROKEN`.
- **Background still** (PID 46): `1 FRAMES … 2 GOOD FRAMES, 8 BROKEN`.
- So packets arrive without counted damage, yet most assembled frames are broken. Next: find where frames break:
  frame boundaries (FID/EOF), packet loss between iTDs, or YUY2 frame size at alternate setting 3.
- The camera's picture is 88.8% non-black with the shell in front (205-DRV-0142).
- **Self-view method.** A camera started in the foreground shows its own screen. Start it in the background, or in a
  wm window.

## The second bench boot of 1216b, 2026-12-16

One MIND boot, 2026-12-16 12:37:47–12:55:46 UTC, under the maintainer's word to MOB of 2026-12-16. Image: bench
branch `claude/205-MOB-0023-a733-bench-1216b`, code c8c65ac1a. ISO before seeding `635c2b77…3f24`, seeded privately
with the owner ID, the firmware and `autorun-bg.msh` (`72a5821c…a913`). Not on trial, returned over effector485; the
original region was written back and verified at 12:57. Logs and files are private, on LEG9 in
`~/mind-wt/a733-notes/bench1216b2/`. Evidence for this board, this image and this boot only (MC-12.1).

- **Two cameras.**
  - Camera 0: `0BDA:3035 "USB 2.0 RDSC Camera"`, high speed, on the XHCI port. UVC 1.00, MJPEG and YUY2, settings up
    to 3072 bytes a microframe.
  - Camera 1: `534D:2109 "USB Video"` (the HDMI capture stick), on EHCI 1 behind a 1A40:0101 hub.
- **Camera 0, still** (PID 42): 320x240 MJPEG, 1 good frame, 0 broken. 74.9% non-black, mean lit colour #08565C: a
  view out of a window.
- **Camera 0, 10 s clip** (PID 43): `80 GOOD FRAMES, 0 BROKEN`, ended by EOF 80. The stream: 3,032,160 bytes, 0
  missed, 0 with errors.
- **Not tested this boot.** The capture stick on EHCI was not opened, so the 64-frame isochronous room (bdfdd117b)
  has no board evidence yet; only its host test covers it.
- Files are private (they show a room): `~/.local/share/mind-bench/a733-wifi-trial/selfview-1216b2/`.

## The third bench boot of 1216b, 2026-12-16

One MIND boot, 2026-12-16 13:22–13:30 UTC (the reboot into it at 13:22:02; the cable answered at 13:22:37), under
the coordinator's conditions of that day, after the NPU agent's fourth boot. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`. The tree is c8c65ac1a's aarch64 build, with `aic8800` rebuilt at b5b1b4377
(`d9ac4b67…`) and the manifest signed again. ISO before seeding `4ac347b5…09ae`, seeded privately with the owner ID,
the firmware and `autorun-selfview.msh` (`1f76d7e0…9342`). Not on trial, returned over effector485. The original
region was written back and verified at 13:31. Logs and files are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b3/`.
Evidence for this board, this image and this boot only (MC-12.1).

- **The capture stick 534D:2109** on EHCI 1 (camera 1, YUY2 640x480 at alternate setting 3, scaled to 320x240):
  - Still (PID 42): 2 good frames, 0 broken.
  - 10 s clip (PID 43): `100 FRAMES … 98 GOOD FRAMES, 1 BROKEN` (1 overflow), ended by EOF 99. The stream: 80816
    packets, 62,437,426 bytes, 0 with errors, 0 dropped, **0 times behind**. In the first bench boot of 1216b it was
    25 good and 200 broken, with the ring 16 frames deep.
  - So with the 64-frame isochronous room (bdfdd117b), the stick's frames come through on this board.
- **The RDSC camera 0BDA:3035** on XHCI (camera 0): still, 1 good frame, 0 broken; dark (0.4% non-black) in the
  evening light.
- Files are private: `~/.local/share/mind-bench/a733-wifi-trial/selfview-1216b3/`. They hold the clip, three of its
  frames and the stills.

## The capture stick at 720p, 2026-12-16 (the display boot)

One MIND boot, 2026-12-16 14:18–14:20 UTC, under the coordinator's conditions of that day. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`. The tree is c8c65ac1a's aarch64 build with `init` and `sunxi_display` rebuilt at
542180b98 and `aic8800` at 781b69c45, the manifest signed again; packaged at 5b6c7bb8d with the link words
`npu-identity` and `a733-720p`. ISO before seeding `52f2ff08…2ccd`, seeded privately with the owner ID, the firmware
and `autorun-selfview.msh`. Not on trial, returned over effector485. The original region was written back and verified
at 14:21. Logs are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b4/`. Evidence for this board, this image and this
boot only (MC-12.1).

- **Clip** (PID 44, camera 1): `102 FRAMES … 94 GOOD FRAMES, 18 BROKEN` (17 by size, 1 overflow). The stream: 84848
  packets, 0 with errors, **120 dropped (queue full), 33 times behind**.
- `camera` answered only 38 reads, at most 654 ms apart, so the queue filled on the reading side.
- The 3rd bench boot gave 98 of 100, 0 behind. The 64-frame ring held there, but not under this boot's load. Not
  explained yet.
- **Still:** 1 good frame.

## The capture stick's lost frames, three boots compared, 2026-12-16

One MIND boot, 2026-12-16 14:40–14:43 UTC, under the coordinator's conditions of that day. Image: bench branch
`claude/205-MOB-0023-a733-bench-1216b`. The tree is c8c65ac1a's aarch64 build with `init` and `sunxi_display` at
4c81e932a and `aic8800` at 781b69c45, signed again, packaged with `npu-identity` and `a733-720p`. ISO before seeding
`8e033b48…544e`, seeded privately with the owner ID, the firmware and `autorun-display2.msh`. Not on trial, returned
over effector485, restored and verified. Logs are private, on LEG9 in `~/mind-wt/a733-notes/bench1216b5/`. Evidence
for this board, this image and this boot only (MC-12.1).

Four 10 s clips of camera 1 (the same `camera -r 10 -t 10`, 640x480 YUY2 scaled to 320x240):

| boot | window | mode | reads answered | most apart | dropped (queue full) | behind | good / broken |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 3rd bench | 36–46 s | 1080p | 67 | 166 ms | 0 | 0 | 98 / 1 |
| display | 36–47 s | 720p crop | 38 | 654 ms | 120 | 33 | 94 / 18 |
| EDID | 28–39 s | 1080p | 22 | 660 ms | 1061 | 65 | 78 / 40 |
| EDID | 57–68 s | 720p scaled | 70 | 640 ms | 251 | 15 | 97 / 10 |

- The losses follow how seldom the reads are answered, not the HDMI mode.
- The packets dropped are `usb_host`'s queue to `video_gw`, which fills when `video_gw` does not drain it. So the
  likelier bottleneck is `video_gw`'s own loop (taking packets and making frames on one thread), not APP's `camera`.
  Not shown yet.
- Next: per-read timing and queue depth in `video_gw` (DRV, this delegation). Nothing to send to APP yet.

## Where the stick's frames go: gaps between pumps, and the loop timed (2026-12-16)

`video_gw`'s own stream lines, from the four clips in the table above:

| Clip | Pumps in 10 s | The longest gap between two | Lost |
|---|---|---|---|
| 3rd bench boot, 1080p | 685 | 39 ms | 0 dropped, 1 broken |
| display boot, 720p crop | 514 | 129 ms | 120 dropped, 18 broken |
| EDID boot, 1080p | 358 | 127 ms | 1061 dropped, 40 broken |
| EDID boot, 720p scaled | 696 | 120 ms | 251 dropped, 10 broken |

- At 640x480 YUY2, setting 3, the stream runs at about 24 KiB a millisecond, so the 64-frame isochronous ring holds
  about 64 ms.
- Whenever `video_gw` went more than about 64 ms without a pump, the ring fell behind and its queue overflowed.
- The clean clip's longest gap was 39 ms; the losing clips' were 120–129 ms.
- What held `video_gw` for over 100 ms is not known. The candidates: the compositor's mark call, a read's answer (the
  frame's copy into the reader's buffer), a request's handling, or the scheduler.

The gateway's loop is now timed by phase (the mark, the pumps, the waiting reads, the receive's wait, a request), and
each stream's end says its longest turn in each and the most one pump took from `usb_host`'s queue. No boot is spent on
it alone: the next board boot with a clip says where the gap comes from. Host tests `video_gw` 12, `uvc` 22, `video` 8.

## Four cameras at once, 2026-12-30

The C615 is no longer attached. The board now has 26E0:6203 on the DWC3, GDZS-DC004-EFVT-IR on EHCI 0, and the capture stick and GDZS-DC004-EFVT-V behind EHCI 1's hub. Images W2 to Z of [the round of 2026-12-30](../docs/boards/orangepi4pro-a733-bringup.md#the-round-of-2026-12-30-main-on-the-board), whose record has the hashes and the table.

- **Three faults were found and corrected,** each in its own task: a ring too short for wide packets on the xHCI (205-DRV-0167), a camera told to stop amid its own packets (205-DRV-0168), and bulk cameras on an EHCI read by waiting transfers (205-DRV-0169).
- **After them** all four stream at 640x480 YUY2 together: 192, 577, 199 and 165 good frames, 3 broken in all.
- **A still** (V, `camera -s`, 26E0:6203 at 320x240): one good frame, `ram:cam0.bmp` of 230454 bytes, 54 more than 320x240 at three bytes a pixel. It stayed on the board and was not looked at. The stills of 2026-12-16 above were.
- **A video with sound** (V) ended at once: the stick's microphone is on EHCI 1, where `usb_host` keeps one isochronous stream at a time, and `audio_gw` is not started on this board.
- **The capture stick's sound** then ran on image AB with 205-DRV-0170's change, not in `main` yet: 48000 frames a second and no error for 10 s alone, and beside the stick's own video and camera V. The board's HDMI carried no sound, so it recorded silence. `init` started `audio_gw` by a bench-only rule; asked of KRN.

## Plan

1. **Trial 17.** `autorun.msh` takes one still and 10 s of video from camera 0 with the shared `camera` program. The
   log names the camera, its mode, the frames and the file sizes; 205-DRV-0138 needs the C615's line too.
2. **Drops.** Measured per stream, from the gateway's counters. Then the C615's microphone alone, then with its video.
3. **Unplug and recovery,** with the maintainer's hands, batched.
4. **The recorder request's** concurrency, fair-delivery and video-contract items, numbered further as they start.

## Acceptance criteria

- [x] On this board (MC-12.1), one camera stream with its frames and drops counted, and a still that decodes. Streams: images Y and Z, 2026-12-30. The still: 2026-12-16, 0BDA:3035, 74.9% non-black.
- [ ] Unplug and replug of a streaming camera, after which the stream comes back, or is refused with a reason.
- [ ] The C615's microphone captured once, alone. The C615 is not attached now (2026-12-30); the capture stick's sound was captured alone and beside its video on image AB, silence as nothing plays there. A microphone that hears something is still to be shown.

## Related

[205-DRV-0138](205-DRV-0138-the-a733s-ehci-registers-and-split-transactions.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), 205-APP-0195, [205-DRV-0156](205-DRV-0156-the-a733s-es8389-audio-over-i2s4.md).
