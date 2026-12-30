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
- [x] The A733: the stick's sound alone and beside its own video, at 48000 frames a second within 1 in 100, the video's frames as good as without it.

## The board, image AB (2026-12-30)

Bench commit 9a8627fdd holds 70394c8f2, and `init` with one bench-only rule: `audio_gw` starts beside `usb_host` where there is no codec. Injected image `03b6c231…`, log `6a3b3d9a…` (private, on LEG9).

| Run | Sound: packets, errors | The stick's video: good / broken |
|---|---|---|
| the sound alone, 10 s | 10003, 0 | — |
| the video alone, 8 s | — | 79 / 0 |
| the video first, then the sound for 10 s | 10005, 0 | 158 / 1 in 16 s |
| the sound first for 16 s, then the video | 16001, 0 | 98 / 1 in 10 s |
| both beside V's bulk stream on the same controller | 10003, 0 | 198 / 1 in 20 s |

- 48 frames a packet on average, one packet a millisecond. `audio_gw` gave its reader 9984 ms of sound in each 10 s, whole buffers, and lost none.
- The one broken frame of a run is the video's first, about 4 KB longer than a frame: the first whole one followed after 1261392 bytes, headers included. The stick sent such a first frame on image Z too, with no sound. V gave 330 / 5; the five are pieces before its first whole frame, as on image Z, in its first stream after Ubuntu's.
- `beep` said at once that nothing plays here, `DEVICE=false`, where it would have waited for good.
- What the sound holds is not shown: the board's HDMI carried none.

## Packets lost on the way (2026-12-31)

The capture stick's check in QEMU failed about once in four runs beside a build: the left channel held the right one's samples. Two faults, both in the code:

- **An iTD that ran during the look lost its place** (`usb_host/src/iso_ring.rs`, on `main` since 158). A look reads the controller's frame first. If the driver is kept from the processor then, an iTD may run and be collected in that very look, and was armed for the frame it had just run in. Its next packet then came out before earlier ones, and the count of late runs went below zero (`18446744073709551615 TIMES BEHIND` in a release build). A camera's packets had the same fault. Now such an iTD is due a ring later (`tests/iso_ring_host.rs` fails without it).
- **A lost packet turned the channels round for good.** The stick's packets end within a frame, so after a lost one nobody knows where a frame begins. Now:
  - the first packet after lost ones carries the error's mark on EHCI and on xHCI: after frames without an iTD or a TD, after a packet in error, after a full queue (`usb.wit`'s text; the wire is unchanged);
  - `audio_gw` then begins such a stream again, whose start says where the frames begin. The reader is told that sound was lost. It cost 64 to 107 ms of sound in QEMU; the board has not run it.
- **A camera's frame** with lost packets in it is now counted as broken where it passed for a good one before.

In QEMU the stick loses a packet of 190 bytes on purpose in each run. The channels kept their places in all 14 runs on xHCI and all 8 on EHCI, beside builds that loaded the machine; one of the EHCI runs lost packets of its own besides.

## Left for others

- `init` starts `audio_gw` on aarch64 for the H5's codec alone. A board with a USB microphone and no codec, as the A733, needs it beside `usb_host` too: KRN's, asked for by message.

## Related

[205-DRV-0169](../issues-done/205-DRV-0169-a-bulk-camera-kept-polled-on-ehci.done) (the bulk cameras on the same controllers), 000-DRV-0073 (USB sound), [205-DRV-0157](205-DRV-0157-the-a733s-usb-cameras-and-microphone.md), [hwdocs/ms2109-hdmi-capture.md](../hwdocs/ms2109-hdmi-capture.md)
