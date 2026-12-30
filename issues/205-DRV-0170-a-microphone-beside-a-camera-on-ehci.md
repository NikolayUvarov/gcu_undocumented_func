# 205-DRV-0170 — A microphone streams beside a camera on an EHCI controller, and the MS2109's sound is read

**Type:** feature (`usb_host`, `audio_gw`, `libmind::uac`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in work (2026-12-30) · **Blocked by:** — for the code; a board without a codec needs `init`'s part (KRN) · **Roadmap:** H / 205 · **Constitution:** MC-11.4, MC-12.1

## Problem

- `usb_host` runs one isochronous stream on an EHCI controller. A camera and a microphone on one controller, or in one device, cannot stream together: the second `select` is refused. MOB's request "UVC and UAC concurrency" ([requests-DRV](requests-DRV.md)) and the microphone criterion of [205-DRV-0157](205-DRV-0157-the-a733s-usb-cameras-and-microphone.md) wait for it.
- The A733's HDMI capture stick (534D:2109, an MS2109) describes its sound as one channel at 96000 Hz. `audio_gw` finds no setting of 48 kHz in it and leaves the device alone. The stick sends two channels at 48000 Hz.
- A USB device that only records takes the whole of the codec's place in `audio_gw`: the machine's speakers fall silent as long as it is plugged in, and with no codec a program that plays waits for good. With the stick's sound read, plugging it into a laptop would do that.

## Plan

- `usb_host/src/ehci.rs`: two isochronous IN streams a controller, one of any size and one of at most 512 bytes a frame, each with its own iTDs, buffers and queue, in one chain of the frame list. They start and stop in any order.
- `libmind/src/uac.rs`: the MS2109's setting read as what it sends. Its stream begins with two bytes that belong to no frame and its packets may end within one, so its frames are put together across packets (`Framer`).
- `audio_gw`: a USB device that only records takes the capture alone, and the codec keeps the output. It does not take the place of a USB device that both plays and records. The codec's levels as set come back with it.
- `tests/audio_stub`: `capture SECONDS`, the capture alone.
- `usb.wit`: the text of `select` says how many streams an EHCI controller runs. No call changes.

## Acceptance criteria

- [ ] Host tests: `tests/usb_ehci_host.rs`, where the controller's model runs iTDs, a microphone and a camera together, whichever starts first; `tests/uac_host.rs`, the stick's own descriptors and frames cut anywhere.
- [ ] The x86 suites `usb`, `ehci`, `audio`, `usbaudio`, `usbload`, `cameras`.
- [ ] The aarch64 build.
- [ ] The A733: the stick's sound alone and beside its own video, at 48000 frames a second within 1 in 100, the video's frames as good as without it.

## Related

[205-DRV-0169](../issues-done/205-DRV-0169-a-bulk-camera-kept-polled-on-ehci.done) (the bulk cameras on the same controllers), 000-DRV-0073 (USB sound), [205-DRV-0157](205-DRV-0157-the-a733s-usb-cameras-and-microphone.md), [hwdocs/ms2109-hdmi-capture.md](../hwdocs/ms2109-hdmi-capture.md)
