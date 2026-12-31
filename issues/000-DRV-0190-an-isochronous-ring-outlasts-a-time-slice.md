# 000-DRV-0190 — An isochronous IN ring on the xHCI runs dry while another service has the CPU

**Type:** fix (`usb_host`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-12-31: written, QEMU and the board to run) · **Blocked by:** — · **Main task:** none · **Roadmap:** A / 158 · **Constitution:** MC-6.5, MC-12.1

## Problem

The Orange Pi 4 Pro's camera 26E0:6203 at 1280x720 in Motion JPEG, on the DWC3's xHCI, loses about 1 % of its packets, alone on its controller. A picture needs all of its packets, so close to half of the pictures are lost.

| Board run of 2026-12-31 (bench images) | Good | Broken | Ring dry | Without a TD |
|---|---|---|---|---|
| AU, first of three streams of 60 s | 531 | 404 | 2959 times | 6.3 s, at most 12.2 ms at once |
| AU, second | 529 | 405 | 2936 times | 6.2 s, at most 12.1 ms |
| AU, third | 535 | 399 | 2985 times | 6.3 s, at most 12.1 ms |
| AS, beside three other cameras, 65 s | 269 | 705 | 3414 times | 7.3 s, at most 12.4 ms |

At 640x480 the same camera is whole (images AW and AX: 701 good, 3 broken), and so are the cameras on EHCI's bulk endpoints.

**The cause.**
- The ring held 32 TDs, one a microframe at this camera's setting: 4 ms.
- `video_gw` computed in these runs: it decoded pictures with the CPU, beside the video engine, to compare them. A service's time slice is 10 ms. `usb_host`, woken by its wait while another service had its CPU, waited until that slice ended, though other CPUs were idle: the kernel moves a waiting task to an idle CPU only from the application band.
- The dry times come every 20 ms while `video_gw` computes and not otherwise.

The kernel's half is the kernel track's to decide. A driver whose ring is shorter than a time slice is wrong either way (MC-6.5).

## What was done

- `usb_host/src/isoch.rs`: an IN stream with a TD each microframe gets a ring of up to 128 TDs, 16 ms. OUT streams and those with a TD each frame keep 32: 32 frames are 32 ms, and a longer OUT ring would only be delay.
- `usb_host/src/pool.rs`: the pages of the streams' rings are given out from one pool of 192 pages, so that a stream takes what is left when another one holds the rest, and never less than the 32 TDs of before.
- The xHCI's event ring has 1024 entries, as each TD ends with an event.
- `usb_host`'s DMA region for an xHCI is 1 MiB (`init`).

## Acceptance criteria

- [x] `tests/usb_isoch_host.rs`: the ring's length for each kind of stream, and the pool.
- [ ] QEMU: the suites `normal`, `usb`, `usbaudio`, `usbload`, `cameras`, `hda` on x86; `normal`, `usb`, `usbaudio` on aarch64.
- [ ] On the A733: the same camera with and without the longer ring, `video_gw` computing.

## Related

[205-DRV-0167](../issues-done/205-DRV-0167-a-high-speed-cameras-wide-packets.done) and [205-DRV-0168](../issues-done/205-DRV-0168-a-camera-whose-close-failed-once.done) (this camera's first streams), [000-DRV-0189](000-DRV-0189-a-picture-whose-end-was-lost-is-not-good.md), 205-DRV-0186, [000-KRN-0276](000-KRN-0276-late-ends-of-timed-waits-counted.md) (late waits), [hwdocs/a733-usb.md](../hwdocs/a733-usb.md).
