# 205-DRV-0167 — A high-speed camera's wide packets on an xHCI: a ring that lasts, and the packets named

**Type:** driver (`usb_host`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in work (2026-12-30) · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-11.4, MC-12.1, MC-12.3

## Problem

On 2026-12-30 the A733's camera 26E0:6203, on the DWC3's xHCI, gave no frame in 5 s at 640x480 YUY2, twice. It streams there with 3072 bytes every microframe (three packets of 1024). `usb_host` counted 9826 packets, none damaged, none missed, and its ring dry 204 times. At 320x240 YUY2 (2400 bytes a microframe) one frame came after 530 ms. A camera with 512 bytes a microframe streamed well on the same port on 2026-12-16 (one dry ring in 10 s, [a733-usb.md](../hwdocs/a733-usb.md)).

Two causes in `usb_host/src/xhci.rs`, both for packets beyond one a microframe:

1. **The ring is too short.** A stream has four pages of buffers. A packet of 512 bytes gives 32 TDs, 4 ms. One of 2400 or 3072 takes a page, so the ring has four TDs, half a millisecond, and `usb_host` looks at it every 2 ms. 9826 packets in 5 s are four at each look: three microframes of four were not asked for.
2. **The TRB does not name its packets.** xHCI 1.0 and later take the packets of a TD's last burst, less one, in the isochronous TRB (TLBPC, bits 19:16). `usb_host` left 0, one packet, for a TD of three. Linux sets it for every USB 2.0 device on such a controller (`xhci_get_last_burst_packet_count`, `drivers/usb/host/xhci-ring.c`, v6.12, GPL-2.0: read as a reference, no text taken). Whether the A733's controller minds is not known.

## Plan

- `usb_host/src/isoch.rs`, without system calls: the TRB's packets, a stream's TDs and its spill's bound.
- A wide stream's ring covers 32 microframes (4 ms) when the pool can spare the pages, 12 of them left for others as beside a bulk stream; never fewer TDs than before. Its spill holds 20 ms of full packets, where 64 KiB held 2.7 ms.
- Streams of narrow packets (a speakerphone, a camera at 512 bytes) keep their ring and spill.

## Acceptance criteria

- [x] Host tests: the packets named for one, two and three a TD and before xHCI 1.0; the TDs of wide and narrow streams, and with a pool that has little left; the spill's bound (`tests/usb_isoch_host.rs`).
- [ ] The x86 suites `usb`, `usbaudio`, `usbload`, `cameras`.
- [ ] The aarch64 build.
- [ ] The A733: 26E0:6203 at 640x480 YUY2 gives frames at the asked rate, its ring dry at most as often as the 512-byte stream's.

## Related

[205-DRV-0157](205-DRV-0157-the-a733s-usb-cameras-and-microphone.md), [158-DRV-0082](158-DRV-0082-a-stream-for-each-camera.md), 000-DRV-0073 and 000-DRV-0094 (the ring's frames and its spill), 205-DRV-0166 (a second reader, whose board check found this)
