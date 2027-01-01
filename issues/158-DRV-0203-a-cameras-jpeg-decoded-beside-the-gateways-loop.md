# 158-DRV-0203: a camera's JPEG decoded beside the gateway's loop

**Type:** Performance (`video_gw`) · **Owner:** DRV · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** [205-DRV-0202](205-DRV-0202-the-next-picture-while-the-last-is-made-pixels.md) · **Roadmap:** H / 158 · **Constitution:** MC-3.3

## Problem

The video gateway has one thread. It takes the cameras' packets, answers the programs and, where no video engine does it, decodes Motion JPEG: 72 ms for a picture of 1280×720 on the Orange Pi 4 Pro. While it decodes it takes packets between two bands of rows, but it answers nobody and decodes nothing else.

- One camera decoded by the CPU beside three decoded by the engine leaves the three 3.7 pictures a second each, instead of 16 to 25 (RI52, 2027-01-01, [hwdocs/a733-ve.md](../hwdocs/a733-ve.md)).
- On a machine without an engine, which is every one but the A733, several cameras of Motion JPEG are decoded one after another on one CPU, whatever the number of its CPUs.

## Plan

1. A Motion JPEG frame that the engine does not take is decoded by a thread of the gateway's, at most one for each camera, started with the first such frame. The loop goes on with packets, requests and the engine.
2. The thread writes into pages of its own, which change places with the stream's once the picture is whole. So a program that reads the stream's last picture meanwhile is not given a half of the next.
3. The gateway decodes in its loop as before where there is no memory for the pages or no thread.

No interface changes, and no new right: the loop looks every millisecond while a read waits, as it does now.

## Acceptance criteria

- [x] Host tests (`tests/video_gw_beside_host.rs`): a frame decoded beside the loop, two at once, a stream closed meanwhile, a frame that does not decode, no memory or no thread.
- [x] The suites `cameras` and `svckill` on x86-64, on 4 CPUs; the new check also on 1. `cameras` has two cameras of Motion JPEG now (`motion_cameras_check`, over `tests/usbredir_stub.py`): every picture of both is whole and its own camera's, the frames cut short are dropped, and a program killed in a read leaves the other alone. With threads that cannot be started, the gateway decodes in its loop, and the check says so.
- [x] On the A733: one camera decoded by the CPU beside three by the engine, and the three keep the rate they have alone, to within a tenth. RI57, 2027-01-01: 24.8, 24.8 and 24.7 pictures a second beside it, 24.8, 24.9 and 24.7 alone. Before (RI56) they had 3.5, 3.6 and 3.4.
- [x] On the A733 with its engine left out: four cameras by the CPU, before and after. At 1280×720: 2.6 to 2.7 pictures a second each before, at most 379 ms apart; 12.0 to 14.4 after, at most 106 ms apart. A bench rule of both gateways left the engine out (a stream asked at 23 pictures a second is decoded by the CPU), not a machine without one.

## Related

- [205-DRV-0202](205-DRV-0202-the-next-picture-while-the-last-is-made-pixels.md), [158-DRV-0084](158-DRV-0084-mjpeg-frames-decoded.md)
- [158-DRV-0082](158-DRV-0082-a-stream-for-each-camera.md)
