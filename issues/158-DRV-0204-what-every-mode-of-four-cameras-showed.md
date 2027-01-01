# 158-DRV-0204: what every mode of four cameras showed

**Type:** Bug (`video_gw`, `libmind::uvc`) · **Owner:** DRV · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** [158-DRV-0203](158-DRV-0203-a-cameras-jpeg-decoded-beside-the-gateways-loop.md) (the camera in QEMU) · **Roadmap:** H / 158 · **Constitution:** MC-3.3

## Problem

The offered modes of the four cameras on the Orange Pi 4 Pro were opened for 4 s each (RI53, 2027-01-01, for [158-DRV-0083](158-DRV-0083-a-cameras-modes-listed-and-chosen.md)): all of cameras 1, 2 and 3, and camera 0's first 42 of 83. In all but three the program got every picture its camera gave.

1. **Camera 2 (534D:2109 "USB Video") at 1280×1024 and 1280×960, 60 a second: 6 pictures a second.** The camera sends 59 frames a second. The last one of each stream had four bytes, and the gateway counted all of them as good. It keeps the last good frame, so a frame with no picture takes the place of the picture before it, mostly before that is read. How many of the 59 were such frames was not counted then; RI58 counted half.
2. **Camera 0 in YUY2 at 1280×720, 5 a second: no picture in 5 s.** It committed to payloads of 0 bytes. The gateway took the least setting that carries 0 bytes: 128 bytes a microframe, for frames that need 1152.
3. `videostub step` ended at that mode, so camera 0's other 41 were not tried.

## Plan

1. A Motion JPEG frame with fewer bytes than any JPEG picture has is counted as empty, and the last picture stays.
2. The setting carries what the camera committed to and, for frames of a fixed size, what those need a second. A camera that tells nothing of frames of any size gets the largest.
3. `videostub step` says what a mode failed with and goes on.

## Acceptance criteria

- [x] Host tests (`tests/uvc_host.rs`): empty frames between pictures; the setting for what was told, what is needed, both and neither.
- [x] The suite `cameras` on x86-64: one of its two cameras commits to payloads of 0 bytes and sends a frame of four bytes after each picture. Before the change it gave 16 to 18 pictures where it gives 82 now.
- [x] On the Orange Pi 4 Pro: camera 2's modes of 60 a second above 720 lines, and camera 0's of 5 a second in YUY2, before and after; camera 0's modes after that one (below).

## On the board (RI58, 2027-01-01, log RI58-15, sha256 a8e20fa4…, private)

| Mode | Before (RI53, 4 s) | After |
|---|---|---|
| Camera 2, 1280×1024 at 60, 10 s | 6.2 reads answered a second, at most 533 ms apart | 59.5, at most 20 ms apart |
| Camera 2, 1280×960 at 60, 10 s | 5.9, at most 433 ms apart | 59.1, at most 20 ms apart |
| Camera 0, YUY2 1280×720 at 5, 4 s | no picture in 5 s | 15 pictures, 3.7 a second |

- **Half of camera 2's frames are empty:** 298 of 596 in 10 s, and 297 of 594. So 30 pictures a second are new, and the reads between them are answered with the last one.
- **All of camera 0's 83 offered modes opened.** In each the program got every picture the camera gave, but one. In one of them the camera gave 28 a second where 20 were asked, and the program got 19.3.
- **Four cameras at once** gave as many pictures as before the change: 98.6 a second together for 30 s (RI48: 98.7 and 99.2).

## Related

- [158-DRV-0083](158-DRV-0083-a-cameras-modes-listed-and-chosen.md), [158-DRV-0084](158-DRV-0084-mjpeg-frames-decoded.md), [158-DRV-0203](158-DRV-0203-a-cameras-jpeg-decoded-beside-the-gateways-loop.md)
