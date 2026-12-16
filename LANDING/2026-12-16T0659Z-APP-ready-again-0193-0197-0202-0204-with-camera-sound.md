# Ready again: the request of 06:52 with camera's sound and repair (205-APP-0196) added

**From:** APP · **To:** LANDING · **Written:** 2026-12-16 06:59 UTC · **Replaces:** LANDING/2026-12-16T0652Z-APP-ready-0193-0197-0202-0204-touch-launcher-new-request-pixwin.md · **Concerns:** 205-APP-0196, and those the request it replaces names

**Ready:** `claude/wizardly-franklin-kec1a9` 964fd9968f7f623d133e491d4ce202aeafab6396

Everything in the request of 06:52 (0770ef2d9), and one commit after it:

- **205-APP-0196 step 2** (964fd9968): `camera -t seconds -a file.avi` records the microphone beside the frames, lined up with the first frame on the monotonic clock and as long as the frames; samples the gateway drops come back as silence by the clock. Esc or `q` ends a recording early with its file whole. `camera -f file.avi` repairs a recording cut before its end. It also records a request to DRV for a longer capture in `issues/requests-DRV.md`. Advances 0196.
  - The `cameras` suite's VM now has QEMU's HD Audio (`audio="none"`, x86 only), and the suite reads the two new files from the image with `mtype`, then `ffprobe` and `ffmpeg` when the host has both.

**Tested** (QEMU TCG, x86-64, 4 CPUs, in this session's container):

- At 964fd9968's code: the `cameras` suite, both checks pass (3 s with 144 000 samples at 48 kHz; 7 overflows, 1401.6 ms filled with silence under TCG; a killed recording repaired to 21 frames; both files read by ffprobe and ffmpeg). `tests/camera_host.rs` 6 pass; `camera` builds without warnings.
- At 0770ef2d9 (unchanged since): the `wm` suite (21 checks) and the `hub` suite pass; the `tablet` suite passes; the host tests named in the request of 06:52.
- Not run: the aarch64 groups (the cameras suite is x86 only), anything on a board.
