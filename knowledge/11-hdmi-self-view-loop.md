# 11 — The HDMI self-view: a board judging its own display through a capture stick on its own USB

**Revision:** 2026-12-16. **Why:** a board's display work needs eyes on the picture, and the maintainer's are not always
at hand. On the Orange Pi 4 Pro (A733) the board's HDMI output was fed into a USB HDMI capture stick plugged into the
same board, and MIND captured its own screen through it. This file is the method, what it showed, and its traps.

**Scope.** One board (Orange Pi 4 Pro, A733), one stick (534D:2109, MacroSilicon MS2109,
`hwdocs/ms2109-hdmi-capture.md` on the A733 bench branch), MIND bench images of 2026-12-16 (205-DRV-0142, 205-DRV-0157).
It shows that some picture of the expected shape reaches HDMI. It says nothing about another monitor's EDID, timing
tolerance or colour (MC-12.1, MC-12.2).

## The loop

1. The board's HDMI goes into the stick, and the stick into one of the board's own USB ports.
2. MIND's `video_gw` takes the stick as a UVC camera. The shared `camera` program grabs a still (`-s file.bmp`) or a
   clip (`-r 10 -t 10 file.avi`) into `ram:link/`.
3. The files are fetched over the cable (effector485 `get`). The stills are judged off the board: the share of
   non-black pixels and the mean lit colour (a small BMP script). PNG copies and a few JPEG frames of a clip are looked
   at.
4. An autorun script (`autorun.msh`, seeded into a private copy of the image) times the captures, so one boot can judge
   several states. For example, the mode the sink's EDID names first, then a mode set 40 s later.

## What it showed (2026-12-16)

- **The firmware's 1920x1080.** The frames show the shell's screen, the camera mark at its top right included.
- **MIND's own 1280x720**, re-timed by `sunxi_display` without scaling: the boot screen's top left, 1.5 times larger, the
  mark cut off.
- **The same with VCH0's scaler:** the whole screen, scaled.
- **The stick's own EDID**, read by MIND over the board's DDC: "HDMI TO USB", preferred 1920x1080.

## Traps

- **The camera in front loops back.** A camera program in the foreground puts its own picture on the screen, so the
  stick films the camera's window filming itself: black. Start the camera in the background (`run camera … &`), so the
  shell's screen stays in front.
- **Camera numbering follows the order of enumeration.** Another UVC camera on a faster controller came up as camera 0
  and the stick as camera 1. Name the stick by index in the script, and check the log's `OPENED CAMERA n "name"` line.
- **The first frame after opening can be dark.** Judge a clip's middle frames, not only the still.
- **RAM.** `ram:link/` is memory on a live boot. A 1920x1080 screenshot is 6 MB, and putting a driver over the cable
  next to it failed with a storage error. Fetch and delete before the next transfer.
- **The stick's own losses.** At 640x480 YUY2 setting 3 it streams about 3 KiB a microframe. `usb_host`'s EHCI ring needed
  64 frames, and frames still drop when `video_gw`'s reads come slowly. Judge the picture from good frames; count losses
  separately (205-DRV-0157).

## Where it is used

205-DRV-0142's display boots. The stills, clips and logs stay private, on the maintainer's machine: they can show the
room.
