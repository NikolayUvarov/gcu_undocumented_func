# 205-DRV-0169 — A bulk camera on an EHCI controller is kept polled

**Type:** feature (`usb_host`, `usb.wit` 1.7) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in work (2026-12-30) · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-11.4, MC-12.1, MC-12.4

## Problem

`bulk-stream` (`usb.wit` 1.6, [158-DRV-0082](158-DRV-0082-a-stream-for-each-camera.md)) keeps transfers queued on a bulk camera's endpoint, so the camera never waits on its reader. Only xHCI has it: EHCI answers invalid, and `video_gw` then reads the camera by one waiting transfer after another. A camera with little memory of its own drops what it could not send in between and marks the frame with the payload header's error bit.

The A733 has two such cameras, both on EHCI: GDZS-DC004-EFVT-IR (0471:A6CD) on the first controller and GDZS-DC004-EFVT-V (0471:A6CA) on the second, behind a hub it shares with an MS2109 capture card. On 2026-12-30, read by waiting transfers, most of their frames carried the error bit:

| Image | IR: good / broken frames | V: good / broken frames |
|---|---|---|
| W2 | 0 / 142, then 6 / 199 beside the capture card | 0 / 2 |
| X | 0 / 142, twice | 0 / 165 |

Under Ubuntu on the same board and ports the same cameras give 25 to 30 frames a second with 0 or 1 errors counted by `uvcvideo`.

## Plan

- `usb_host/src/ehci.rs`: up to two bulk IN endpoints of a controller kept polled. Each has a ring of 64 transfers of a page (`BULK_STREAM_BYTES`), at least 16 when descriptors are short, with buffers from the end of the DMA region, below the companion's loan and beside an isochronous stream. What ended goes in order into a spill of 1 MiB, and its transfer goes back on the ring at `usb_host`'s pace, also while another transfer is waited for.
- After an error the client gets an entry with bit 15. `usb_host` clears the device's halt and arms the ring anew from DATA0.
- The host's data toggle follows the device's after CLEAR_FEATURE(ENDPOINT_HALT) and SET_INTERFACE (USB 2.0, 9.4.5 and 9.4.10). Until now EHCI's stayed as it was.
- `usb.wit` 1.7: the same call and wire, answered on EHCI. OHCI and DWC2 refuse it as before.
- EHCI's isochronous packets are read from DMA memory by loads of 32 bytes too ([205-DRV-0167](205-DRV-0167-a-high-speed-cameras-wide-packets.md)).

## Acceptance criteria

- [x] Host tests against the controller's model (`tests/usb_ehci_host.rs`): payloads shorter than a page, of whole pages and of 65536 bytes come whole and in order; a transfer elsewhere does not hold them up; a client that does not read loses nothing; a stall is said once and the stream runs again; the toggles stay in step after the stream; two such endpoints fit beside a stream of 3x1024 bytes and the companion's loan; an unplugged camera leaves nothing behind.
- [ ] The x86 suites `usb`, `ehci`, `usbaudio`, `usbload`, `cameras`.
- [ ] The aarch64 build.
- [x] The A733: each GDZS camera at 640x480 gives frames at the asked rate with at most 1 in 100 broken, alone and beside the capture card on the same controller. Met with two remarks on V: its rate and its first stream (below).

## The board, image Z (2026-12-30)

Bench commit 60e6e1046 holds e838dbe21; injected image `701b65d3…`, log `733b77ff…` (private, on LEG9). 640x480 YUY2, frames good / broken:

| Stream | IR on EHCI 0, asked 30 a second | V on EHCI 1, asked 25 a second |
|---|---|---|
| alone, 10 s | 290 / 0 | 163 / 9 |
| opened again, 6 s | 171 / 0 | 98 / 0 |
| beside the capture card (159 / 0), 8 s | — | 131 / 0 |
| all four cameras at once | 577 / 1 in 20 s | 165 / 0 in 10 s |
| at the end, 6 s | 171 / 0 | — |

- No transfer ended in error. The rings never stood empty but for the IR camera's, twice, with all four cameras open. The spills held 277 KB at most and were never full.
- Beside the four, 26E0:6203 on the xHCI gave 192 / 1 and the capture card 199 / 1.
- **V's rate is the camera's own:** 16.4 to 16.7 frames a second. Its ring never stood empty, so transfers always waited for it. Minutes later, under Ubuntu on the same port, `uvcvideo` counted 167 frames of it in 10.05 s where 25 a second were asked. The room was dark; that the exposure sets the pace is a guess.
- **V's nine broken frames came before its first whole one,** 271 ms after the open, and together they hold one frame's bytes. The first packet of that stream was no payload header. Ubuntu had been reading the camera when the board was rebooted, so these are most likely the rest of that stream.

## Related

[205-DRV-0157](205-DRV-0157-the-a733s-usb-cameras-and-microphone.md) (the board's cameras), [158-DRV-0082](158-DRV-0082-a-stream-for-each-camera.md) (the same on xHCI), [205-DRV-0167](205-DRV-0167-a-high-speed-cameras-wide-packets.md), 100004-DRV-0067 (the companion's loan)
