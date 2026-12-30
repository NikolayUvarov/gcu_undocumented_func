# 205-DRV-0168 — A camera whose stream's close failed once is not found again

**Type:** defect (`video_gw`, `usb_host`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in work (2026-12-30) · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-11.4, MC-12.1

## Problem

On 2026-12-30, on the A733 (image W2, the round of 205-DRV-0167), the camera 26E0:6203 gave 76 good frames of 2400-byte packets. At the stream's close its SET_INTERFACE 0 ended with completion 4 (a transaction error) after 42 ms, beside the camera's own packets. `video_gw` said `CAMERA "USB 2.0 Camera" GONE`, and the camera was not listed again in the 230 s that followed, though it was still plugged in: no port change was logged.

It happened again in image X (same day, the 320x240 setting's close, 41 ms), where the request was repeated after the endpoints were dropped: it failed as well, and so did every later request to the camera. So the camera itself had stopped answering. At the closes of its other streams that day SET_INTERFACE took 30 to 103 ms.

Under Ubuntu on the same board and port, the same evening, the same camera streamed 640x480, 640x480 at 30, 1280x720, 320x240 and 640x480 again (YUY2, `v4l2-ctl --stream-mmap`, no error counted by `uvcvideo`), each closed before the next. So the camera stands a close.

Two causes:

1. **The camera is told in the middle of its own packets.** Since 000-DRV-0081 a close sends SET_INTERFACE first and drops the endpoints after it, for a speakerphone that counted the playback frames it lacked. An IN stream has nothing to lack. Linux ends the transfers and drops the endpoints before the request (`usb_set_interface`, `drivers/usb/core/message.c`, v6.12, GPL-2.0: read as a reference, no text taken).
2. **`video_gw` keeps the claim of a camera it dropped.** `Usb::lost` takes the camera off the list and gives neither of its interfaces back to `usb_host`. The next look claims only interfaces nobody holds, so the camera is found again only when it is plugged in anew or `usb_host` restarts.

## Plan

- `usb_host`: a close of streams that only bring drops their endpoints first, then sends SET_INTERFACE (`close::device_first`). One that plays keeps 000-DRV-0081's order.
- `video_gw`: a camera lost alone gives its control and streaming interfaces back; the next look, 2 s later at most, finds it if it is still there and answers. One that was unplugged answers not-found, as before.

## Acceptance criteria

- [x] Host test: which streams are closed by telling the device first (`tests/usb_close_host.rs`).
- [ ] The x86 suites `usb`, `usbaudio`, `usbload`, `cameras`.
- [ ] The A733: 26E0:6203 streams at 320x240, is closed, and streams again.

No test in QEMU makes a device fail a SET_INTERFACE, so the camera's interfaces given back are read from the code alone.

## Related

[205-DRV-0167](205-DRV-0167-a-high-speed-cameras-wide-packets.md) (the stream it was seen on), [205-DRV-0157](205-DRV-0157-the-a733s-usb-cameras-and-microphone.md), 000-DRV-0081 (the close's order)
