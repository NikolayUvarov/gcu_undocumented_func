# 205-DRV-0202: the video engine works on the next picture while the last is made pixels

**Type:** Performance (`sunxi_ve`, `video_gw`, `picture.wit`) · **Owner:** DRV · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** [205-DRV-0186](205-DRV-0186-the-a733s-video-engine-decodes-jpeg.md) · **Roadmap:** H / 205 · **Constitution:** MC-3.3, MC-12.4

## Problem

Four cameras at 1280×720 give 115 pictures a second together on the Orange Pi 4 Pro. Their programs get 54 (RI35, 2027-01-01, each program 13.5 a second).

A picture goes through three steps, one after the other, and each waits for the one before:

| Step | Who | Time |
|---|---|---|
| The JPEG decoded | the video engine | 7 ms |
| Its two planes made pixels | `sunxi_ve`, on a CPU | 4.7 ms |
| The pixels copied to the program, and the loop | `video_gw`, on a CPU | about 5 ms |

So the engine works for two fifths of the time, with pictures waiting for it.

## Plan

1. **`picture.wit` 2.0:** pictures have numbers. `start` takes a second one beside the one named in `keep`, and `take` names the one it wants. Every picture that is not kept is dropped, so a client that went away leaves nothing behind. `busy` when the two do not fit.
2. **`sunxi_ve`** splits its pool in two halves, each with room for 1280×720 of 4:2:2 and a JPEG of 752 KiB. A larger picture takes the whole pool and goes alone, as before. The second one starts the moment the first has ended, before the first is made pixels.
   - The pool stays as it is: the machine's region for DMA has 4.7 MiB left of 16.
   - The engine is never stopped or reset with a picture in work (it hangs the board, 205-DRV-0186). A picture that is not wanted any more is waited for.
   - A picture behind one that never ends is damaged too, and its client decodes it itself.
3. **`video_gw`** gives the engine a picture as soon as its read is due, holds at most two there, and takes the first in its loop. Reads were already answered out of turn (158-DRV-0082).
4. **`video_gw` takes the requests that wait before it takes a picture from the engine.** It took one a turn, a turn was a whole picture long, and each program sends two requests a picture. So the other programs' reads stood in the queue and the second place at the engine stayed empty (RI40). Each camera is pumped every 3 ms at most meanwhile.
   - It takes them for 10 ms at most. One request can take much longer: where the CPU decodes one camera's pictures, 90 ms each, the other programs waited up to 0.7 s (RI46).
5. **A stream whose picture the engine failed at eight times in a row asks again every 30 s.** It gave the engine up for good before, although `init` starts a killed service again after a minute.

## Acceptance criteria

- [x] Host tests on the model engine: two at once with their pixels right, the second in work before the first is painted, no room, what is kept and what is dropped, one that never ends, bytes changed at random beside a whole picture.
- [x] On the board: four cameras at 1280×720 get more pictures: 58.5 a second in all before, 99 after (RI41, and RI45, RI47 and RI48, 2027-01-01; [hwdocs/a733-ve.md](../hwdocs/a733-ve.md#two-pictures-held-at-once)).
- [x] On the board: pictures taken two at a time are those of the decoder in software, to within the rounding: 389 of four cameras compared, 351 of them taken while the engine held a second one, at most 3 of 255 apart (RI52, 2027-01-01).
- [x] On the board: the service and the cameras' programs killed under four streams, the streams go on, and come back to the engine once its service is back. Four kills of `sunxi_ve` in 3 s: 370 ms between two pictures at most while the CPU decoded; the service came back after its 60 s of rest, and all four streams were at the engine again 2.4 s later. Twelve kills of the programs: each camera opened again at once (RI47, 2027-01-01).
- [x] On the board: one camera decoded by the CPU beside three by the engine, and the three go on: 269 ms between two pictures at most, where it was 0.7 s (RI52). They go on slowly: 3.7 pictures a second each instead of 16 to 25, since the gateway's one thread spends 72 ms on each of the other's pictures. That is [158-DRV-0203](158-DRV-0203-a-cameras-jpeg-decoded-beside-the-gateways-loop.md).
- [x] The `cameras` suite on x86-64, where there is no engine, and `svckill`, which stops `video_gw` under a stream.

## Related

- [205-DRV-0186](205-DRV-0186-the-a733s-video-engine-decodes-jpeg.md), [hwdocs/a733-ve.md](../hwdocs/a733-ve.md)
- [158-DRV-0082](158-DRV-0082-a-stream-for-each-camera.md)
