# 158-DRV-0082 — `video_gw`: a stream for each camera, so two cameras show at once

**Type:** driver (`video_gw`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-11-22: a stream for each camera, `usb_host` keeping each bulk camera polled (`usb.wit` 1.6), opens and reads that wait deferred; the maintainer's look at two windows on the Ryzen successful; the five minutes with frame counts, a real switch and the gate to come) · **Blocked by:** — · **Main task:** [158](158-video-capture.md) · **Constitution:** MC-6.1, MC-11.4, MC-12.1

## Problem

`video_gw` holds one stream. It lists every camera ([158-DRV-0072](158-DRV-0072-every-usb-camera-and-bulk-streaming.md)), but a second program that opens another camera is refused while the first streams. The maintainer asked for both ways at once (2026-11-21): two windows with a live picture each, **and** one program that switches between the cameras. The Ryzen has two USB cameras (`0471:A6CA` and `0471:A6CD`), each straight in a root port of its own xHCI.

`idl/video.wit` already says that a camera has one owner at a time. So the interface does not change: the gateway's one-stream limit goes.

## What exists

- **The gateway's change,** written on 2026-11-21 and not committed:
  - a stream for each camera, keyed by the camera, one owner each; a second owner of a camera that is held gets `busy`;
  - while one reader waits for its frame, the other cameras' transfers are pumped;
  - `video/synthetic` beginning with `2` gives two test patterns.
- **A QEMU suite `cameras`,** written beside it: two test patterns listed, one recorded for 8 s (80 frames) while a still is taken of the other, and the camera a program holds is busy for another. It passed on the bench tree, which had APP's `camera -c` merged.
- **On the Ryzen** that gateway is in release 202611211156. Nobody has looked at its picture yet.

## Plan

1. Commit the gateway's change with its host cases.
2. Add the `cameras` suite to `tests/qemu_smoke.py`, `scripts/ci_local.sh` and `.github/workflows/ci.yml`, once `camera -c` is in `main`.
3. On the Ryzen, with both cameras:
   - two `camera -c <n>` windows in `wm`, both live, for five minutes; `video_gw`'s frame counts for each;
   - one `camera` that switches (`n` or Tab) while a second program holds neither camera, and while it holds one;
   - what each camera's stream costs its bus (isochronous or bulk, the setting chosen), from the gateway's lines.
4. Update `README.md` and `docs/api` where they say one stream.

## Acceptance criteria

- [x] `cameras` runs in the gate and passes: two cameras streaming to two programs at once; a held camera is `busy` for another program (the group "x86: keys, shell, tools", green in round 264, 2026-12-31).
- [ ] On the Ryzen two windows show the two cameras at once for five minutes, with the frame counts recorded; the maintainer saw both pictures move. This holds for that machine and those cameras (MC-12.1).
- [x] One program switches between the cameras while the other window stays live (in QEMU, and for five minutes on the Orange Pi 4 Pro beside two other programs, 2027-01-01; in the maintainer's look of 2026-11-22 on the Ryzen, [158-DRV-0083](158-DRV-0083-a-cameras-modes-listed-and-chosen.md)).
- [x] `idl/video.wit` is unchanged by this task (its 1.1 is 158-DRV-0083's; `usb.wit` 1.6 is this task's, for the bulk streams).

## Progress (2026-11-21)

**The gateway's change, reviewed and committed** on `claude/158-DRV-0082-two-cameras-and-their-modes`:
- **The choices that need no device** are in `video_gw/src/choices.rs`: which camera a number names, whether a program may open it beside the streams held, how many patterns `video/synthetic` asks for. Host cases: `tests/video_gw_host.rs` (6).
- **Fixed against the bench diff:**
  - a stream whose camera went is marked so: it takes no more packets, holds its camera for nobody, and is closed without asking the device;
  - a pattern's reader waits for its frame while the cameras' streams are pumped, rather than in one sleep of up to a second.

**Two bulk cameras at once on the Ryzen failed** with the bench diff (release 202611211156, the maintainer at the keyboard, 2026-11-21, log `S/rz-cam-user1.txt`):
- **One program switching** between the cameras worked: for example camera 1 for 61 s, `618 FRAMES`, the camera's `1756 GOOD FRAMES, 63 BROKEN`.
- **Two programs at once did not.** Camera 0 streamed; camera 1, opened beside it, got `NO GOOD FRAME FOR 5000 MS: 0 GOOD FRAMES, 2 BROKEN (THE LAST 65524 BYTES OF 153600), 12 PACKETS` twice, and camera 0's picture jerked.
- **Why, as the code reads:**
  - every bulk read is one blocking call to `usb_host`, which queues one transfer and waits for it;
  - the camera streams from its commit on at its sensor's pace, and `pump_bulk` read a camera until a whole frame ended (about 33 ms);
  - meanwhile the other camera's endpoint had no transfer, so nothing was read from it and its buffer overflowed; its frames came cut (65524 bytes, one payload of three).
- **The change:** while two bulk cameras stream, a pump is one transfer of 16 KiB at most, the cameras in turn, and the loop waits 1 ms at most for a request. Each camera then waits one 16 KiB transfer of the other's, not a frame. The close line of a bulk stream now gives its pumps and its transfers' time (`… PUMPS, … TRANSFERS IN … MS OF … MS OPEN, THE LONGEST … MS`), to see where the time goes.
- **Run on the Ryzen, 2026-11-21 15:04-15:07 UTC: it does not cure it.** The gateway was 164518a43's, put in with `replace`. Both cameras were read by `tests/video_stub` from `data/link/`, started from the console's shell, 320×240 YUY2 at 10 a second:
  - **camera 1 alone:** 10 s, 226 good frames and 32 broken; `1000 TRANSFERS IN 9976 MS OF 10038 MS OPEN, THE LONGEST 249 MS`. Each transfer waits for the camera's bytes, about 10 ms on average, so the gateway spends almost all its time inside transfers;
  - **both, in 16 KiB turns:** camera 0 opened, then camera 1 beside it 9 s later. Camera 1 gave no good frame in 5 s: `10 PUMPS, 10 TRANSFERS IN 1883 MS OF 5109 MS OPEN, THE LONGEST 216 MS`. Camera 0 lost its frames too from then on: `NO GOOD FRAME FOR 5000 MS`, then closed with 133 good and 14 broken, `593 TRANSFERS IN 13280 MS OF 15685 MS OPEN, THE LONGEST 417 MS`;
  - **both, in 4 KiB turns** (a test build): the same. Camera 1 had `10 TRANSFERS IN 1846 MS`, 3.9 KiB each, the longest 207 MS; camera 0's longest transfer was 598 MS.
- **What this shows:**
  - once the two streams run together, a single transfer of a few KiB takes about 200 ms, against 10 ms alone, whatever its size;
  - so the cameras do not merely overflow between short turns: each stalls while the other's transfer holds the gateway (and `usb_host`, which waits for each transfer before it answers), and then starts again late.
- **The cure:** keep transfers queued on both endpoints at once, as Linux's `uvcvideo` keeps several URBs per stream. `usb_host` then reads both cameras while the gateway does other work: a bulk IN stream, through a new call of `usb.wit` (1.6), drained as an isochronous one is. That is the next commit.
- **The bulk IN stream** (`usb.wit` 1.6, `usb_host/src/xhci.rs`):
  - **`bulk-stream(handle, address, on)`** keeps a claimed interface's bulk IN endpoint polled on xHCI. Up to 32 transfers of a page (`mind::usb::BULK_STREAM_BYTES`) stay queued on the endpoint's own ring, as many as leave 12 pages of the controller's pool free, 8 at least.
  - **`isochronous` gives them** in order: an empty one too, since it ends a payload; bit 15 for one that ended in error, after which the endpoint is reset on both sides and polled again.
  - **`bulk` is refused** on the endpoint while the stream runs. The stream ends with `on` false, with the interface's release, or with the slot; the endpoint's ring then goes back to it.
  - **EHCI keeps no such stream** (invalid).
- **The gateway with it:** a bulk camera's endpoint is kept polled from its commit to its close, and its transfers are taken without waiting. Where usb_host refuses (EHCI), the gateway reads by waiting transfers as before and says so. The turn-taking of 16 KiB is gone. A stream's close line now gives its pumps and the longest gap between two (`… PUMPS IN … MS, THE LONGEST GAP … MS, BULK KEPT POLLED BY USB_HOST`): usb_host's queue for the camera must outlast that gap.
- **Run on the Ryzen, 2026-11-21 15:23-15:51 UTC: the two cameras stream at once.** `usb_host` (13ea6031d) and `video_gw` were put in with `replace` (until the next boot). `usb_host` came back with every device, and `usb_storage` started afresh with the same medium. `tests/video_stub` read the cameras from the console's shell:
  - **320×240 YUY2 at 10 a second each**, camera 0 for 40 s and camera 1 for 30 s beside it (the gateway of ab90e40b2):
    - camera 0: `401 FRAMES`, the camera's `664 GOOD FRAMES, 0 BROKEN`;
    - camera 1: `300 FRAMES`, `684 GOOD FRAMES, 127 BROKEN`;
    - `KEPT POLLED BY 32 TRANSFERS OF 4096 BYTES` on each controller; `0 WITH ERRORS`; the longest gap between two pumps 63 and 78 ms;
    - alone in the morning, camera 1 had broken 32 of 258 frames.
  - **640×480 each, 20 s** (c687acf56's gateway):
    - camera 0 at 25 a second: `499 FRAMES`, `331 GOOD FRAMES, 0 BROKEN`, longest gap 10 ms;
    - camera 1 at 30 a second: `599 FRAMES`, `569 GOOD FRAMES, 3 BROKEN`.
  - The figures hold for that machine and those cameras (MC-12.1).
- **What is left:**
  - **The longest gaps come from the gateway holding itself:** 283 to 475 ms, while the other camera's stream closed or changed its mode. Frames of the camera beside it break meanwhile. An earlier line here put this down to the reset itself, which was wrong. The logs give it to two things:
    - **my own waits:** 250 ms after each close (c687acf56) or before each re-open (b712571ac);
    - **the camera's late answer:** after its reset (setting 0 selected again), camera 0 answered the next probe late. From close to the probe's answer took 412 ms with no wait (`2211.670 CLOSED` to `2212.082 ASKED`) and 404 ms after the 250 ms wait.
    - The clear-halt and the reset together took 32 to 35 ms (from `BULK STREAM ENDED` to the close's line).
  - **The maintainer has not looked at two windows yet.** The machine runs these builds until its next boot for that.
- **The reset at close off the gateway's main path** (the owner session's step 2):
  - **At a bulk camera's close** only its stream in `usb_host` ends (`bulk-stream` off: two controller commands). The closing program then has its answer.
  - **The clear-halt and the reset come after it,** one a turn of the gateway's loop, every stream pumped between (`Usb::step`).
  - **An open of the camera that comes sooner waits for it with its answer deferred** (`Call::defer`, as `audio_gw` keeps its waiters). It is held in a short list (4 at most), and the camera counts as held, so a third program is refused as busy. Meanwhile the gateway goes on serving the other programs: their reads, and so their pictures, go on. The loop runs the camera's remaining steps, and once the camera has settled it opens it (`open_stream`) and answers. A wait longer than 2 s, or no room in the list, does it in the open itself, as before.
  - **The settling** starts at 250 ms after the reset. A probe and commit that still take more than 20 ms lengthen it by that time, up to 1 s (`choices::Settle`, `learned`). Camera 0's figures above would make it 400 ms after one change.
  - **What the maintainer saw** (2026-11-21, the gateway of b712571ac with `usb_host` 13ea6031d): two `camera` windows showed both cameras at once. Pressing `n` in one window froze the other for a moment, then both ran normally. That freeze is this flaw: the gateway held every program while the camera it reopened settled, and while its probe was answered late.
  - **The log says** `STOPPED n MS AFTER ITS CLOSE: CLEAR-HALT a MS, SETTING 0 b MS, A STEP A TURN` and, at a re-open, `PID n WAITS FOR CAMERA c TO SETTLE; THE OTHER PROGRAMS ARE SERVED MEANWHILE`, then `OPENED AGAIN n MS AFTER ITS RESET, w MS AFTER IT WAS ASKED (THE OTHER PROGRAMS SERVED MEANWHILE); ITS PROBE AND COMMIT p MS; IT SETTLES s MS NEXT`.
  - **Tested:** host cases (`tests/video_gw_host.rs`: the steps' order, the settling, what it learns).
  - **Run on the Ryzen, 2026-11-21 18:43-19:01 UTC** (release 202611211819, ABI 37, whose `usb_host` is 5046dfbc6's; `video_gw` put in by `replace`, `tests/video_stub` from the console):
    - **Camera 1 for 60 s at 320×240 beside camera 0** opening each of its offered modes in turn, 2 s each (1698c7b07):
      - all 30 re-opens of camera 0 waited, deferred (`PID 71 WAITS FOR CAMERA 0 TO SETTLE`), and opened 0.25 to 0.47 s after they were asked;
      - the settling learned from the first probe, 134 ms late: 250 ms became 384 ms, and every later probe and commit took 6 to 14 ms;
      - camera 1 got 1529 good frames and 178 broken in 60 s, near what it breaks alone.
    - **The same with the read gaps logged** (8ca499a80): camera 0's own reads were answered at most 100 to 101 ms apart in its YUY2 and MJPEG modes up to 1024×768.
    - **The stop's steps:** the clear-halt takes under 1 ms. The reset (setting 0) took 31 to 45 ms in 46 of 50 stops, and 413 to 445 ms in four, each after a Motion JPEG or a failing stream. During those it holds the gateway, since a control transfer waits in `usb_host`.
    - **A stop by the clear-halt alone** (a test build, not committed): MJPEG to MJPEG and YUY2 to MJPEG changes took effect, but MJPEG 800×600 to YUY2 640×360 did not (no good frame in 5 s, frames of another length). The reset stays.
  - **What is still open (found on the run):**
    - **A read that waits for its frame holds the gateway:** while camera 0's YUY2 1280×720 stream gave no good frame, its reader waited the whole 5 s, and camera 1's reads waited with it (`329 READS ANSWERED, AT MOST 5004 MS APART`).
    - **The cure is to defer reads as opens now are.** A read's lent buffer is minted into a slot of its own, and its answer comes when its frame is ready, so one camera's wait never holds another program.
  - **Deferred reads** (the commit after 0bc1d14a8):
    - **A read of a camera stream whose frame is not there yet** mints its lent buffer into a slot of its own (`CAP_GRANT`, as `camera` and the stub lend it), maps it, and saves its answer (`defer_read`). The request's own slot is freed for the next request.
    - **Each turn of the loop looks at every waiting read once** (`poll_camera_at`, the old wait's one pass, with the frame's number and time fixed when the read came). It answers the read when its frame is ready or FIRST_MS passed without one, then frees its mapping and slot (`finish_read`).
    - **Reads of the test patterns are answered as before,** at their time, and so is a camera read when one of these steps fails or 8 already wait.
    - **Run on the Ryzen, 2026-11-21 19:42-19:43 UTC** (release 202611211911, `video_gw` of 3dba2c434 by `replace`, then put back): camera 1 at 320×240 for 30 s beside camera 0 in YUY2 1280×720 for 12 s, the case that held camera 1's reads 5 s before.
      - Camera 1: `297 READS ANSWERED, AT MOST 298 MS APART`, with 791 good frames and 78 broken.
      - Camera 0 gave 88 good frames this time and 49 broken (`AT MOST 428 MS APART`), where it had given none beside camera 1. So the 5 s case itself did not recur, and the deferral of a read that waits 5 s is not yet shown.
      - The patterns do not reach this in QEMU.
    - **YUY2 at 1280×960 and 1280×720 beside a second camera break almost every frame at about 133 KB:** about the 32 pages `usb_host` keeps queued (128 KiB), which the camera fills in a few ms at the bus's rate. MJPEG frames of those sizes (0.1 to 0.2 MB) stream beside another camera.
    - **The other cases:** more pages need more of `usb_host`'s DMA memory, which `init` grants (KRN). Or the gateway may prefer MJPEG for large sizes beside another stream.
- **What this `usb_host` does differently for devices that are not cameras:**
  - **The bulk stream:** it is made only when a client calls `bulk-stream`. In the tree only `video_gw` calls it: `rg bulk_stream` finds its two calls and the library's wrapper. A bulk stream takes the controller's pages, but leaves 12 of its 64 free, so a device plugged in meanwhile still gets them, and gives them back at its end.
  - **Unchanged code paths:** without a bulk stream, `streams_of`, `end_streams`, `stream_event`, `take_stream`, `queue_td`, `isochronous` and `release` run as before. Each new branch is taken only for a stream marked bulk. An isochronous stream still takes at most 4 pages (`ISO_PAGES`, the old `STREAM_PAGES`).
  - **The one change with no bulk stream:** `bulk` is refused (invalid) on an endpoint that has a stream on the same endpoint number. Before, it put a transfer on the ring that endpoint had before its setting changed.
  - **Why no device of ours meets it:** no device used with MIND Core has a bulk and an isochronous endpoint at one number:
    - the keyboards, mice and tablets have interrupt endpoints;
    - the USB drives have bulk ones;
    - the CH340 and FT232 have bulk ones;
    - the USB audio devices have isochronous ones;
    - Bluetooth's isochronous settings are not selected.
  - **The gate:** the suites `usb`, `ehci`, `usbaudio`, `link`, `iso` (a USB boot disk), `boot` (its EHCI disk) and the USB image's boot ran with this `usb_host`. Their results are in the progress below.
- **What the gate shows:** the `cameras` suite checks two streams of the gateway at once, with the patterns. Nothing in the gate shows two real streams starving each other:
  - QEMU 8.2 has no USB camera (`-device help` lists none);
  - the bulk stream of `usb_host` is not reached by any QEMU device, and is evidence on the Ryzen alone;
  - the suites `usb`, `ehci`, `usbaudio` and `link` passed with the new `usb_host` (LEG9).
- **Tests run on LEG9 on the branch's last code** (15a7d674d):
  - **`cameras`** passed; its `camera -c` part was skipped there.
  - **On a local tree with APP's branch merged** (`claude/wizardly-franklin-kec1a9`, never pushed), `cameras` passed whole: the two patterns through the stub, then through `camera -c`, with 8 s recorded beside a still of the other and the first camera busy for a third.
  - **`bench`, `wm` and `vfs`** passed (33 checks); their camera checks run on the test pattern.
  - **`host_tests.sh`** ran up to its OpenSSH tests, every test before them passing. The OpenSSH tests failed for want of the unpacked `sshd`, which was lost with `/tmp`, and the steps after them did not run.
  - **The host tests this work touches** passed by themselves: `uvc` 19, `video_gw` 9, `video` 6, `idl` 10, `idl_fuzz` 3, `usb_hub`, `iso_ring`, and `tests/idl_test.py`.

**The `cameras` suite** (`tests/qemu_smoke.py`, in the gate's group `x86: keys, shell, tools`):
- **Through a test program of DRV's,** `tests/video_stub` (`videostub CAMERA SECONDS [WxH] [RATE]`, built by `scripts/x86_fixtures.sh`), since `camera -c` (158-APP-0147) is not in `main`: two patterns listed; the first read for 8 s (81 frames) while the second is read for 3 s (28 frames), each its own pattern (the second's counter 300 ahead); the first busy for a third program; camera 2 not found. Passed on LEG9.
- **Through `camera -c`** when the tree has it (the bench diff's checks: a recording of one, a still of the other, the first busy); until then the suite says it skipped that part.
- **What the gate cannot show:** two real streams starving each other. QEMU 8.2 has no USB camera device (`-device help` lists none), and the patterns move no USB transfer. Only the Ryzen's two cameras show it.


**The maintainer's look, 2026-11-22** (the Ryzen at its keyboard, release 202611212244 with 5145dab32's `usb_host` and `video_gw` as the boot image's services, the two cameras `0471:A6CA` and `0471:A6CD`; the steps the owner session passed to him from CAM's check). His words: «1, 2. всё так; 3. всё так; 4. всё так; 5. выход из камеры работает. Проверку считаю успешной.» That is, by his own look:
1. **Two windows:** `wm camera -c 0, camera -c 1` showed both cameras at once, both moving.
2. **The next-camera key:** `n` in one window, while the other window kept moving with no pause. Camera 1 being held by the other window, the program closed its camera, was refused the other and opened its own again (the deferred re-open); the freeze he had seen on 2026-11-21 is gone.
3. **MJPEG:** camera 0 at `-z 1280x720 -r 25`, which the gateway streams as MJPEG (YUY2 gives 10 a second at that size).
4. **Both cameras in MJPEG at once:** both at 1280×720.
5. **Leaving:** Esc or `q` ends a camera.

This holds for that machine, those cameras and that release (MC-12.1).

**What it meets of the criteria:**
- **The second (on the Ryzen):** not ticked. He saw both pictures move, but the five minutes with frame counts recorded were not done at his look. The runs under CAM's lease give frame counts over 20 to 60 s.
- **The third (a switch while the other window stays live):** not ticked. The other window stayed live, but with both cameras held there was nothing to switch to: `n` came back to its own camera. A real switch needs a free camera, or a third source beside the two windows.
- **The first (`cameras` in the gate):** waits for the landing round.

- **Tested for landing, 2026-11-21/22:**
  - **5046dfbc6** (the branch with `main` 3c5ef74ca, in the landing queue since 22:06 UTC):
    - LEG9: the full `host_tests.sh` (254 groups, 6427 tests) and the QEMU suites `cameras` (with `camera -c`), `usb`, `ehci`, `iso`, `usbaudio`, `link`, `bench`, `wm`, `vfs`, `boot` and the USB image's boot;
    - the aarch64 part on x32-128 through Effector (Ubuntu 22.04, QEMU 8.2.2 from qemu.org, AAVMF 2022.02, TCG): all 19 groups.
  - **f3898fde6** (5145dab32 with `main` a9d6433db):
    - LEG9: the full `host_tests.sh` went through whole on its second run (254 groups, 6442 tests). The first stopped at `improve`'s `every_command_against_a_hub`, a chance failure in `main` (APP's 100003-APP-0156 mends it). The QEMU suites `cameras`, `usb`, `ehci`, `usbaudio`, `bench` and `wm` passed;
    - the aarch64 part on x32-128: running when this was written (its figures go into the landing request).
- **The boot image's own services on the Ryzen** (release 202611212244, 5145dab32's `usb_host` and `video_gw`; 2026-11-22 02:34-02:36 UTC, nothing replaced):
  - camera 1 at 320×240 for 40 s beside camera 0 stepping through its modes: every re-open deferred, 0.28 to 0.45 s, camera 1's reads at most 265 ms apart (396 answered);
  - both cameras in MJPEG 1280×720 at once: 147 and 222 frames decoded, reads at most about 0.4 s apart.
- **A limit that stays:** a YUY2 stream of 640×480 or more beside a second camera can break every frame at about 133 KB. That is `usb_host`'s queue of 32 pages (128 KiB), which a camera's burst fills within a few milliseconds of a pump gap. It happened with 640×480 after an MJPEG mode, and with 1280×720 once. MJPEG frames of the same sizes (0.1 to 0.25 MB) stream beside another camera, and the default 320×240 does.
  - **More pages** need more of `usb_host`'s DMA memory, which `init` grants (KRN).
  - **Or the gateway** may choose MJPEG for large sizes when another stream runs.
- **The spill** (the owner session's next item, 2026-11-22):
  - **What it does:** `usb_host` no longer leaves a bulk stream's finished TDs on the ring until the gateway takes them. Every STREAM_MS (2 ms), and at each request, it moves their bytes, oldest first, into the stream's spill, and the TDs go back on the ring at once (`Xhci::spill_streams`, `usb_host/src/spill.rs`).
  - **What the gateway gets:** the spill first, in the same form as before (two length bytes, bit 15 an error, then the bytes, an empty transfer too), then the TDs.
  - **Its bound:** 1 MiB a stream, eight times the 32 pages. A full spill leaves the transfers on their TDs, so the camera waits as before.
  - **The log:** the end of a stream says the spill's most and how often it was full (`ITS SPILL HELD n BYTES AT MOST, FULL m TIMES, k LEFT UNREAD`).
  - **The aim:** a camera's burst then waits on the gateway only when 1 MiB is waiting, not 128 KiB. A 640×480 YUY2 frame is 0.6 MB.
  - **Host cases:** `tests/usb_spill_host.rs`, for the order, the empty and failed transfers, the bound, and a small buffer taking whole transfers only.
  - **Run on the Ryzen, 2026-11-22 04:51-04:56 UTC** (release 202611220438, `usb_host` of 5d4087bd6 by `replace`, then put back; camera 1 at 320×240 beside camera 0):
    - **YUY2 640×480 at 25:** 191 good frames and 87 broken in 12 s, every broken one whole (614 400 bytes, none cut at 133 KB). The spill held 273 KB at most, never full. Before the spill: 0 good of 84, all cut at 133 KB.
    - **YUY2 1280×720 at 10:** 73 good frames and 45 broken, again whole (1 843 200 bytes); the spill at most 158 KB.
    - **Camera 1 beside them:** 452 good and 125 broken in 20 s.
    - **Camera 0 in 640×480 alone:** 294 good and 7 broken in 12 s.
    - **So the queue limit is mended.** The frames that still break beside a second camera come whole: not lost bytes.
  - **Why they break, now counted:** each broken frame is counted once for every cause it had (`uvc::Causes`): the payloads' error bit, a host controller's error, a payload header that does not parse, more bytes than a frame holds, a bulk payload that started without a valid header or whose transfer failed, or the wrong size alone. Every frame's end is counted as by EOF or by a new frame ID. The close line gives them (`BY: n ERROR BIT, … SIZE; ENDED BY EOF n, BY FID n`).
    - A frame counted broken at its exact size points to an overflow: its end was not seen, and the next frame's bytes ran into it. The bulk start count would show whether a payload of a multiple of 4096 bytes ended without a zero-length packet, so that the next payload's header went in as data.
    - Host cases in `tests/uvc_host.rs`.
  - **Run on the Ryzen, 2026-11-22 07:12-07:21 UTC** (release 202611220644; `video_gw` of 8a8793af6 and `usb_host` of 5d4087bd6 by `replace`, then both put back; the stub typed on the console):

    | Camera 0 (GDZS-DC004-EFVT-V) | Beside it | Good | Broken | Error bit | Overflow |
    |---|---|---|---|---|---|
    | YUY2 640×480 at 25, 12 s | nothing | 300 | 0 | 0 | 0 |
    | YUY2 640×480 at 25, 12 s | camera 1 at 320×240 | 299 | 8 | 6 | 0 |
    | YUY2 1280×720 at 10, 12 s | nothing | 117 | 20 | 16 | 0 |

    - **Camera 1** (GDZS-DC004-EFVT-IR) at 320×240 for 45 s, camera 0 beside it for 12 s of them: 1229 good and 90 broken, 88 by the error bit and 2 by overflow.
    - **Everywhere else 0:** no damaged transfer, no bad header, no spill full, no transfer error.
    - **So most broken frames are whole frames the camera itself marked in error** (the payload header's ERR bit), not frames the gateway assembled wrong.
    - **They come under load:** none from one camera at 640×480 (15 MB/s). Some came with a second camera beside it (about 20 MB/s in all), and more from one camera at 1280×720 (18 MB/s).
    - **A guess, not shown:** the 32 TDs of 4 KiB on the camera's bulk ring last about 7 ms at 18 MB/s. If `usb_host` puts none back meanwhile, the camera sends nothing and its own buffer overflows. It waits like that for another device's synchronous transfer, whose wait takes events but does not spill.
    - **The causes after `OVERFLOW` were cut:** a log record holds 200 bytes, so the counts of bulk failed, size and the ends by EOF and by FID were lost. The close line is now three lines.
  - **What the next run says** (written after that run, not run yet):
    - `usb_host` says each time a bulk ring stood empty: when, for how long, what its spill held, and the transfer or command `usb_host` waited for (`BULK RING EMPTY n AT s S: NO TD t MS, …; WAITING ON SLOT a ENDPOINT b FOR w MS`). Up to 64 such lines a stream, then counts. The stream's end adds `ITS RING STOOD EMPTY n TIMES, t MS IN ALL, AT MOST m MS`. This is the same tool as 000-DRV-0094's for isochronous rings.
    - `video_gw` asks the camera why (VS_STREAM_ERROR_CODE_CONTROL, GET_CUR) after a frame it marked in error, 8 times a stream at most, and says the codes at the close (`ITS ERROR CODE, ASKED n TIMES: …`). It stops asking once a request is not answered.
  - **The cameras run of 2026-11-22 10:36–10:38 UTC** (release 202611220957; `video_gw` of 3eb13b74c; `usb_host` of 0cfbcf847, which puts TDs back during other transfers' waits too, 000-DRV-0094 step 2; raw lines in `S/handoff/cam/0094-runs-C-D-and-cameras.txt`):
    - **The cameras do not answer VS_STREAM_ERROR_CODE_CONTROL.** It was not answered once, and then not asked again.
    - **Camera 0 at 640×480:** beside camera 1, 197 good and 7 broken (3 by error bit, 4 by size); alone, 198 good and 0 broken.
    - **Camera 0 at 1280×720 at 10:** 111 good and 1 broken (overflow). The 07:12 run had 117 good and 20 broken, 16 by error bit.
    - **Camera 1 at 320×240 for 45 s:** 1324 good and 1 broken. The 07:12 run had 1229 and 90.
    - **The bulk rings** stood empty 1 to 5 times a stream, 0.1 ms at most, never in a wait.
    - **A guess, not shown:** the camera's error bit nearly went once `usb_host` refilled during other devices' waits (the stick's log writes, a log read over the cable). It was one run each, and the light differed: camera 0 gave about 17 frames a second at 640×480, 25 at 07:12.
- **A restarted `usb_host` left `video_gw` with stale cameras** (found on that run): the old entries stayed beside the new (`CAMERAS: 0 V, 1 V, 2 IR, 3 IR`), and "camera 1" named a handle of the old instance. Its probe answered not-found.
  - **The fix:** the client counts its attaches (`Host::attaches`, `libmind/src/usb.rs`), and each camera keeps the count it was claimed under. After its claims, `look` drops a camera of an earlier count (`CAMERA "…" GONE: USB_HOST STARTED AGAIN`); a stream on it fails its next pump and is marked gone.
  - **On the Ryzen** (the run above, after `usb_host`'s `replace`): the first open after the restart still failed (`"GDZS-DC004-EFVT-IR": PROBE FAILED (NotFound)`), and the next look dropped both cameras (`CAMERA "…" GONE: USB_HOST STARTED AGAIN`) and claimed them again, `CAMERAS: 0 V, 1 IR`. The first look after a restart only learns that the instance is new: its first claim is refused as invalid, and the attach comes at the next claim.
  - **The mend:** `look` claims once more at once after such a refusal, so that look already drops the old cameras. `Host::claim` itself stays as it is, since `usb_storage`'s recovery reads that refusal as a new instance. Not run on the Ryzen yet. No QEMU device is a camera.

**For a successor:** the state on 2026-11-22, the branches, how the Ryzen runs are made and the helpers are in [000-DRV-0094](../issues-done/000-DRV-0094-an-isochronous-in-ring-does-not-run-dry-while-its-client-is-slow.done#for-a-successor-state-on-2026-11-22-1850-utc).

**One program between two cameras, 2027-01-01.** `tests/video_stub` has `switch CAMERA OTHER TIMES SECONDS [WxH] [RATE]`: it opens one, closes it, opens the other and comes back, as `camera`'s key does, and says how long it had no picture. The `cameras` suite runs it twice (`cameras_switch_check`):
- over both patterns, three times: four streams, each with its own pattern's counter;
- while another program reads the second pattern: the switch is refused `busy`, the program goes back to the first, and the other's stream misses no more than three frames of 150.

**Five minutes on the Orange Pi 4 Pro, 2027-01-01** (image RI53, log RI53-28, sha256 f7bfa782…, private), three programs at 1280×720 in Motion JPEG:
- **Camera 2** was read for 300 s: 8940 good pictures and 30 broken, 8748 to the program (29.2 a second, at most 246 ms apart).
- **Camera 3** was read for 300 s: 4852 and 11, 4995 to the program with the last one repeated (16.6 a second, at most 259 ms apart).
- **Meanwhile one program went from camera to camera:** 21 streams of cameras 0 and 1 in turn, each losing at most one picture; three of camera 0 with camera 3 refused `busy` in between; then cameras 1 and 0 ten times at 640×480 in YUY2.

## Related

[158-DRV-0072](158-DRV-0072-every-usb-camera-and-bulk-streaming.md) (every USB camera listed), [158-APP-0147](../issues-done/158-APP-0147-switching-between-cameras-in-camera-and-wm.done) (`camera -c`, `n`, Tab), [158-DRV-0083](158-DRV-0083-a-cameras-modes-listed-and-chosen.md) (a camera's modes).
