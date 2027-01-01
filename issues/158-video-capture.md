# 158 — Video capture devices: cameras through a video gateway

**Type:** drivers + service · **Owner:** the kernel session (`claude/youthful-mendel-mf1soy`): `usb_host`'s isochronous transfers and the UVC class, taken from the drivers track at the maintainer's word (2026-10-09); the tools track for the programs · **Priority:** P1 (the maintainer's MacBook Pro camera, 2026-10-09) · **Status:** open · **Blocked by:** — (the USB stack, step 1 below, is done: [164](../issues-done/164-usb-hid-keyboard-and-mouse.done)) · **Roadmap:** tracks A and G · **Constitution:** MC-3.3, MC-10.2, MC-11.4 (a camera is a sensor of the user's surroundings), Appendix B.6

## Problem

MIND Core can speak (`tts`) and hear (`listen`, voice V0–V2), but it cannot see. There is no driver for a camera and no service that hands frames to a program with the user's consent.

## Plan

1. **A general USB stack** — done in [164](../issues-done/164-usb-hid-keyboard-and-mouse.done): `usb_host` and `idl/usb.wit`; a UVC driver needs isochronous transfers added to it. Originally: `usb_storage` drove the xHCI controller only for one mass-storage device.
   - Split it into an xHCI host-controller driver (`usb_host`: ports, enumeration, device and configuration descriptors, control, bulk, interrupt and isochronous transfers; USB 2 and 3) and class drivers that get one device's interface through it.
   - `usb_storage` becomes the first class driver. This is also the path to USB HID (keyboards and mice without the legacy PS/2, see `docs/legacy.md`).
2. **UVC class driver** (`uvc`, USB Video Class 1.1/1.5): the video control and streaming interfaces, the formats and frame sizes a camera offers (YUY2, MJPEG), isochronous or bulk streaming, payload headers and frame assembly.
3. **Video gateway** (`video_gw`, `idl/video.wit`), like `audio_gw` for sound:
   - It lists the cameras with their formats and opens a stream (format, size, rate).
   - Frames go to the client through a shared ring like `mind::netring` (issue 107), with timestamps from the monotonic clock. It converts YUY2 to the screen's pixel format on request.
   - **Consent:** a program gets a camera only through `REQUEST_CAMERA`, lent by the shell after the user agreed to it for that program. The gateway logs every open and close.
   - **Indicator:** while any stream is open, the compositor shows a camera mark that no program can hide.
4. **A test source.** QEMU 8.2 has no camera device (`-device help` lists none), so CI cannot test a camera.
   - `video_gw` gets a synthetic source (moving test pattern, frame counter, timestamps) when no camera is present and the test asks for it. It plays the role the WAV source plays for voice.
   - A real camera reaches QEMU with USB passthrough (`-device qemu-xhci -device usb-host,vendorid=…,productid=…`) for manual tests on a host with a webcam.
5. **Programs** (tools track):
   - `camera`: shows the stream in a window (088) or full screen, takes a still (BMP, as `screenshot`) and records (AVI/MJPEG, as `record` in 093);
   - later, vision for the voice dialogue: describing what the camera sees through a model on the host bench, the way `hear` works.

## Progress (2026-10-06)

Steps 3–5 are done on the synthetic source; step 2 (UVC with isochronous transfers in `usb_host`) is open.

- **Done — the gateway** `video_gw` (a boot service), `idl/video.wit` 1.0:
  - `cameras`, `open` (one owner a camera; a stream whose owner ended is closed), `read` (the next frame into a lent buffer, when it is due), `frame` (its number, time and size), `close`.
  - Every open and close is logged with the PID.
- **Done — the test source** (`libmind/src/video.rs`), only when the boot disk holds `video/synthetic`: eight colour bars moving left 4 pixels a frame, and the frame number in 32 cells of the bottom 16 rows. The module also has the YUY2 conversion a UVC camera will need.
- **Done — consent:**
  - `init` gives the gateway's only client to the shell (`SLOT_CAMERA` = 24, so `SLOT_DYNAMIC` is now 25).
  - The shell lends it for `REQUEST_CAMERA` (8192). It asked `<NAME> ASKS FOR THE CAMERA. ALLOW? (Y/N)` every time until 2026-10-09, when the maintainer ruled that a tool started for its purpose gets its device without a question (CONTRIBUTING.md); the camera mark still shows while a stream is open.
  - A script must declare `camera` too (msh's words; `gpio` was added there as well).
- **Done — the indicator:**
  - `display.wit` 1.1 `camera`: the gateway's heartbeat while a stream is open.
  - The compositor draws a green camera mark left of the capture dot for 1.5 s after the last heartbeat, on the framebuffer only.
- **Done — `camera`:**
  - it shows the stream (screen or `wm` window);
  - `-s` writes a still (BMP);
  - `-t` records an AVI of Motion JPEG frames (`mind::jpeg`, `mind::avi`, as `record`).
- **Done — tests:**
  - `tests/video_host.rs`: the pattern, the counter read back, sizes, YUY2.
  - QEMU `vfs` suite, x86 and aarch64 (`camera_check`, `camera_files`):
    - the shell asks, and a refused `camera` runs without a camera;
    - a still whose pixels are the pattern's frame exactly;
    - 3 s at 10/s give 30 frames numbered over 29 steps, every timestamp on the rate's grid (a slow encoder repeats pictures), and ffprobe reads the AVI;
    - the camera mark is on the screen during the stream and gone after it.
- **Fixed on the way:**
  - **The loader's slots:** the loader's list of slots a launcher may fill lacked `SLOT_GPIO` (207) and now `SLOT_CAMERA`; both are allowed.
  - **A program that ends at once:** a screen program that ended before the shell's `FOCUS` (`camera` without a camera, on aarch64) lost its output and its exit notice. The shell now starts foreground programs in front with `commit-in-front` (issue 160), so the kernel's foreground exit path keeps both.
  - **A frame wait of a minute** ([158-DRV-0001](../issues-done/158-DRV-0001-video-gw-frame-wait.done), 2026-10-07): `video_gw` read the clock twice. A frame that came due between the reads wrapped the wait into the kernel's 60 s cap, which left no frames and no camera mark. The gateway now reads the clock once a pass.
- **Camera time:** a reader slower than the rate (MJPEG under TCG on aarch64) gets the latest frame. `camera -t` keeps camera time: each number it did not get repeats the picture before it, as `record` keeps screen time. Every timestamp lies on the rate's grid.
- **Changed — "a program without it gets `ERR_RIGHTS`":** a program without `REQUEST_CAMERA`, or one the user refused, holds no capability to the gateway at all. Nothing in its capability space names the gateway, which is a stronger property than a refusal by the gateway. The test checks the refused program.
- **Open:**
  - step 2, UVC (isochronous transfers in `usb_host`, payload headers and frame assembly, with host tests) and a camera passed through to QEMU (manual);
  - YUY2 and MJPEG sources;
  - vision for the voice dialogue.

## The MacBook Pro's camera (2026-10-09)

The maintainer asked that the mind can use the test MacBook Pro's camera, started by an explicit program (`camera`) now and as a service started by hand later (173).

- **Where the camera sits.** On the MacBook Pro Retina of 2012 the FaceTime HD camera is expected, from Linux reports, to be a USB video class device (05AC:8510) on the internal EHCI side. The later models use a PCIe camera that is not UVC. The hardware report (174-KRN-0038) and `usb_host`'s log will say which.
- **What it needs, in order:**
  1. EHCI running on the Mac: [211-DRV-0004](../issues-done/211-DRV-0004-ehci.done), whose registers the kernel refused until [211-KRN-0021](../issues-done/211-KRN-0021-registers-inside-a-page.done) moved them (in `fast-test`, waiting for the maintainer's run);
  2. isochronous transfers in `usb_host`, on EHCI (iTD) and on xHCI. QEMU's `usb-audio`, an isochronous device, tests the transfer path without a camera;
  3. the UVC class itself (step 2): the probe and commit of a format, payload headers, frame assembly, and YUY2 and MJPEG into `video_gw`.

## Progress (2026-10-09): the UVC driver, made and host-tested; the Mac's run left

The camera came to the kernel session on 2026-10-09 (its owner line). Step 2 is written. QEMU 8.2 has no video class device and no other high-speed isochronous one, so the iTD path runs only on the MacBook Pro. What it does there is not known until the maintainer's run.

- **`usb_host`, EHCI: one isochronous IN stream a controller.**
  - **The ring.** A ring of up to 64 iTDs, one a frame. Frame list entry j names iTD j mod n, and that iTD then links to the interrupt chain.
  - **The buffers.** Each microframe's transaction has up to 3 × 1024 bytes (Mult). The region grew by 776 KiB to hold the ring: `EHCI_DMA_BYTES`.
  - **Collecting.** Each look collects every iTD the controller finished, in the order of the frames they ran in. Each iTD remembers the frame it was armed for, counted past the frame list's wrap.
  - **Arming.** Every free iTD at least two frames ahead of the controller is armed again. A controller may hold an iTD up to a frame (its isochronous scheduling threshold).
  - **Its test.** The order (`usb_host/src/iso_ring.rs`) is host-tested against a model of the controller (`tests/iso_ring_host.rs`). A look at least every n − 2 frames loses no frame. Later looks lose frames but keep the order, never arm an iTD the controller may hold, and count the losses. A first version that walked the ring from one pointer stalled behind an unarmed iTD; the model found it.
  - **The queue.** Packets wait in a queue of 1 MiB. When it is full, new ones are dropped and counted.
  - **Polling.** While a stream runs, `usb_host` collects every tick, and again at each request.
  - **Not done.** Split isochronous (siTD) for a full-speed camera behind a hub, and isochronous on xHCI. `select` refuses both, with a log line.
- **`idl/usb.wit` 1.2.**
  - `select(handle, alternate)`: SET_INTERFACE, then the setting's endpoints written back, and its isochronous IN endpoint's stream started; setting 0 stops it. `control` now refuses SET_INTERFACE.
  - `isochronous(handle, address, offset, length)`: whole packets, each after two length bytes (bit 15: an error the controller reported).
  - `BADGE_VIDEO` (class 0x0E). `init` gives `video_gw` that client in `SLOT_DEV1`.
- **`mind::uvc`** (host-tested, `tests/uvc_host.rs`):
  - the control and streaming interfaces, the input header, YUY2 and MJPEG formats, frame sizes with listed or continuous intervals, and the isochronous alternate settings;
  - the probe and commit controls by UVC version (26, 34 or 48 bytes);
  - the choice of the smallest YUY2 frame size that holds the picture asked for, the slowest interval that is fast enough, and the setting carrying the committed payload size;
  - frames from payloads: FID, EOF, ERR, a damaged packet, a header of the wrong length, too many bytes.
- **`video_gw`.**
  - It claims a camera's interfaces from `usb_host` at start and whenever one is asked for, and reads its descriptors and product name.
  - It logs the formats, frame sizes and settings, then probes and commits, and logs what the camera committed.
  - It selects the setting and takes the packets every tick while the stream is open.
  - It gives frames on the rate's grid, scaled to the size asked for (`mind::video::yuy2_scaled`).
  - Without a good frame for 5 s, a read fails and the log says what came: packets, bytes, broken frames, the first header.
  - The USB camera is listed first, the test pattern after it.
- **Open:**
  - the maintainer's run;
  - MJPEG (no decoder yet);
  - bulk streaming;
  - siTD and xHCI isochronous;
  - a camera passed through to QEMU (manual).

## The Mac's run (2026-10-10): the camera streams from the shell's screen

The maintainer ran `fast-test` bc681376b8d8 on the MacBook Pro (`log:boot0001.log`, `hw0001.txt`, photos of the screen).

- **What the log shows.**
  - `video_gw` found the FaceTime HD camera: `05AC:8510`, UVC 1.00, isochronous endpoint 82, YUY2 from 160×120 to 1280×720 and MJPEG.
  - `camera`, started from the shell's screen, opened it at 320×240 and 10/s on setting 2 (512 bytes a microframe). The first frame came after 433 ms.
  - Over 6 s it got 64 frames, 72 assembled whole and none broken. `usb_host` counted 29 467 packets, 11 294 936 bytes, none with errors, dropped or late.
  - So EHCI's iTD ring and the UVC class work on the Mac.
- **What does not work yet: the camera from `wm`.** From `wm`'s menu or `console`, `camera` ends with "no camera was granted": `wm` neither holds nor passes `SLOT_CAMERA`.
  - At the maintainer's choice the tools track does it, with the shell in a window and the full `console` (211-APP-0040).
  - The request is in [requests-APP.md](requests-APP.md) ("The camera from `wm`, and the shell in a window").
  - The kernel track's part is `SLOT_SHELL`.
- **Still to see on the Mac:** the picture in a window (after the request above), the camera mark, and `camera -s still.bmp`.

## The second run on the Mac (2026-10-10): jerky in a `wm` window, fixed

`fast-test` a00618b, `camera` from `wm` (its own pixel window, 1920×1200):

- **The stream was clean.**
  - Over 73 s the USB side counted 358 705 packets, none with errors, dropped or late.
  - `video_gw` assembled 875 whole frames, none broken: about 12 a second. The camera slows below its 15/s in dim light.
  - `camera` read 737, its 10 a second.
- **The picture was jerky:** it ran, stopped, and went on.
  - The cause: `camera` drew each frame into its pixel window but did not publish it (`mind::windowed::flush`).
  - So `wm` showed the window only when something else redrew it: the pointer, another window.
  - On the shell's screen there is no window, so it ran smoothly.
- **The fix.** `camera` publishes each frame as it draws it. The function does nothing without a window.
- **Resizing.** The maintainer asked the picture to follow the window's size. It kept its 320×240: cut off in a smaller window, small in a corner of a larger one.
  - `camera` now takes the size `wm` gives (`mind::windowed::pixels_resized`) and scales each frame to fit the window whole, its aspect kept, centred on black.
  - At the window's first size (the stream's) the frame is copied pixel for pixel.
  - On the shell's screen it stays at its own size, centred, as before. That leaves the camera mark's corner free, and spares a Retina screen 5 million pixels a frame.
  - A way back to the content's size is `wm`'s: requested from the tools track in `requests-APP.md`.

## Acceptance criteria

- **QEMU** (CI, synthetic source):
  - a program with `REQUEST_CAMERA` gets frames at the requested rate with increasing timestamps and the expected pattern;
  - a program without it gets `ERR_RIGHTS`;
  - the camera mark is on the screen while the stream runs;
  - `camera` writes a still and a 3-second AVI that ffprobe accepts.
- **USB:** `usb_storage` works unchanged on top of `usb_host` (the `ahci`/USB image suites).
- **Manual** (documented): with a passed-through webcam, `camera` shows its picture.
- **The MacBook Pro** (the maintainer's run): `camera` shows the FaceTime HD camera's picture in its window, the camera mark is on, and `camera -s still.bmp` writes a still of it. These were the drivers track's request until the camera came to the kernel session on 2026-10-09; the request is withdrawn from `requests-DRV.md`.
- **Host tests:** UVC payload-header parsing and frame assembly (with packet loss); YUY2 conversion.

## Related

[093](../issues-done/093-screen-recording.done), [088](../issues-done/088-text-window-manager.done), [107](../issues-done/107-batched-frame-path.done), [docs/voice](../docs/voice/README.md), [docs/legacy.md](../docs/legacy.md).
