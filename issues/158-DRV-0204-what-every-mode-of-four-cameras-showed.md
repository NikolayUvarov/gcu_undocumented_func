# 158-DRV-0204: what every mode of four cameras showed

**Type:** Bug (`video_gw`, `libmind::uvc`) · **Owner:** DRV · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** [158-DRV-0203](158-DRV-0203-a-cameras-jpeg-decoded-beside-the-gateways-loop.md) (the camera in QEMU) · **Roadmap:** H / 158 · **Constitution:** MC-3.3

## Problem

The offered modes of the four cameras on the Orange Pi 4 Pro were opened for 4 s each (RI53, 2027-01-01, for [158-DRV-0083](158-DRV-0083-a-cameras-modes-listed-and-chosen.md)): all of cameras 1, 2 and 3, and camera 0's first 42 of 83. In all but three the program got every picture its camera gave.

1. **Camera 2 (534D:2109 "USB Video") at 1280×1024 and 1280×960, 60 a second: 6 pictures a second.** The camera sends 59 frames a second. The last one of each stream had four bytes, and the gateway counted all of them as good. It keeps the last good frame, so a frame with no picture takes the place of the picture before it, mostly before that is read. How many of the 59 were such frames was not counted.
2. **Camera 0 in YUY2 at 1280×720, 5 a second: no picture in 5 s.** It committed to payloads of 0 bytes. The gateway took the least setting that carries 0 bytes: 128 bytes a microframe, for frames that need 1152.
3. `videostub step` ended at that mode, so camera 0's other 41 were not tried.

## Plan

1. A Motion JPEG frame with fewer bytes than any JPEG picture has is counted as empty, and the last picture stays.
2. The setting carries what the camera committed to and, for frames of a fixed size, what those need a second. A camera that tells nothing of frames of any size gets the largest.
3. `videostub step` says what a mode failed with and goes on.

## Acceptance criteria

- [x] Host tests (`tests/uvc_host.rs`): empty frames between pictures; the setting for what was told, what is needed, both and neither.
- [x] The suite `cameras` on x86-64: one of its two cameras commits to payloads of 0 bytes and sends a frame of four bytes after each picture. Before the change it gave 16 to 18 pictures where it gives 82 now.
- [ ] On the Orange Pi 4 Pro: camera 2's modes of 60 a second above 720 lines, and camera 0's of 5 a second in YUY2, before and after; camera 0's modes after that one.

## Related

- [158-DRV-0083](158-DRV-0083-a-cameras-modes-listed-and-chosen.md), [158-DRV-0084](158-DRV-0084-mjpeg-frames-decoded.md), [158-DRV-0203](158-DRV-0203-a-cameras-jpeg-decoded-beside-the-gateways-loop.md)
