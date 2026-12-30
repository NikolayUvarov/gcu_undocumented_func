# 205-DRV-0168 — A camera whose stream's close failed once is not found again

**Type:** defect (`video_gw`, `usb_host`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in work (2026-12-30) · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-11.4, MC-12.1

## Problem

On 2026-12-30, on the A733 (image W2, the round of 205-DRV-0167), the camera 26E0:6203 gave 76 good frames of 2400-byte packets. At the stream's close its SET_INTERFACE 0 ended with completion 4 (a transaction error) after 42 ms, beside the camera's own packets. `video_gw` said `CAMERA "USB 2.0 Camera" GONE`, and the camera was not listed again in the 230 s that followed, though it was still plugged in: no port change was logged.

Two causes:

1. **`video_gw` keeps the claim of a camera it dropped.** `Usb::lost` takes the camera off the list and gives neither of its interfaces back to `usb_host`. The next look claims only interfaces nobody holds, so the camera is found again only when it is plugged in anew or `usb_host` restarts.
2. **The close is tried once, at its worst moment.** `usb_host` tells the device first and drops the endpoints after, whatever the answer (000-DRV-0081). A request that failed beside a full stream is not repeated once the bus is quiet.

## Plan

- `video_gw`: a camera lost alone gives its control and streaming interfaces back; the next look, 2 s later at most, finds it if it is still there. One that was unplugged answers not-found, as before.
- `usb_host`: a SET_INTERFACE that failed with a completion code is sent once more after the endpoints are dropped. One that timed out is not. The log line says `FAILED AND THEN DONE`.

## Acceptance criteria

- [ ] The x86 suites `usb`, `usbaudio`, `usbload`, `cameras`.
- [ ] The A733: after a close that failed, the camera is opened again without being plugged in anew.

No test in QEMU makes a device fail one SET_INTERFACE, so the repeated request and the camera found again have a board's evidence only.

## Related

[205-DRV-0167](205-DRV-0167-a-high-speed-cameras-wide-packets.md) (the stream it was seen on), [205-DRV-0157](205-DRV-0157-the-a733s-usb-cameras-and-microphone.md), 000-DRV-0081 (the close's order)
