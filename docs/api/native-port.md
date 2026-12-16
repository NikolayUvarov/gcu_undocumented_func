# A native program for a port: the `skeleton` example, and what a port can rely on

**Issue:** [205-APP-0195](../../issues/205-APP-0195-the-native-recorders-integration-checks.md) · **Program:** [`skeleton/`](../../skeleton/src/main.rs) · **Interfaces:** the system calls `CLOCK` and `LOG` ([README](README.md)), `idl/rtc.wit`, `idl/sysinfo.wit`, the launch requests in `libmind/src/process.rs` · **Constitution:** MC-3.1, MC-3.3, MC-11.5, MC-12.1, MC-12.3

This page is for a team that ports a program written for Linux, such as the external team's video recorder, to MIND Core. It says what a native program can rely on today, what is a gap, and whose the gap is. The recorder's own control interface belongs to that team, and this page names none of it. The window side has its own page: [pixel-window.md](pixel-window.md).

## The smallest program: `skeleton`

`skeleton` is a console program: about fifty lines in `main.rs`, with the parts that need no system in `report.rs`. Start it from the shell:

```text
skeleton [SECONDS]      1 to 3600, default 5
```

It prints:

- the two clocks;
- whether each grant it asked for was lent, and an answer from the one it uses;
- a line a second;
- `SKELETON: ENDED AFTER n MS`.

In the console, Esc or Ctrl+C stops it. Started with `run skeleton &`, it is stopped with `kill PID`.

### Its entry

- **`mind::entry!(main)`** declares the program's start. `main` gets the boot information, and the process exits when `main` returns.
- **`mind::about!(TEXT)`** is the first statement of `main`. It holds the help text: `skeleton --help` prints it, and the shell's `help skeleton` reads it from the file without starting the program.
- **`mind::request!(…)`** is a note in the program file. It names what the program asks its launcher for. `skeleton` asks for:
  - `REQUEST_CONSOLE`: its lines go to the shell that started it;
  - `REQUEST_SYSINFO`, `REQUEST_NETWORK` and `REQUEST_CAMERA`.

### Its clocks

- **The monotonic clock** is `mind::time::monotonic_ns()`: nanoseconds since boot. `clock_info()` adds the clock's resolution and the TSC's rate, or 0 when the clock is the timer tick.
- **Sleeping.** `mind::time::sleep(ms)` ends at the first tick after the time asked: 1 ms on x86, 10 ms on aarch64. Input wakes it early.
- **Ticks without drift.** `skeleton` computes each tick's time from its start, not from the last tick, so a late tick does not move the next one.
- **The wall clock** comes from the RTC service: `mind::rtc::local_date_time()` and `mind::rtc::zone()`. A program that shows the time often uses `mind::rtc::Clock`, which reads the service about once a minute. Without an RTC service, `skeleton` says there is no wall clock.

### Its log

`mind::println!` writes a line to the task's log.

- A console program's lines appear in the console of the shell that started it.
- A program started in the background keeps them in its log, and the shell's `logs PID` drains it.
- A program started from `wm` prints to neither the serial line nor a console. `logs PID` reads it.

### Its grants

- **How a grant is lent.** The launcher (the shell) reads the request note and fills a capability slot for each grant it lends. A program sees a filled slot or an empty one: `mind::dev::cap_info(slot).0 != 0`.
- **The program cannot tell why a slot is empty.** It may have been refused, or the service may not run. The shell says which, and `skeleton` only says `NOT LENT (REFUSED, OR NO SUCH SERVICE)`.
- **Started by the user** from the shell, a program gets what it asks for if the service runs. Exceptions:
  - the network goes through the policy broker, which refuses a program it has no policy for. The shell then prints `NETWORK FOR skeleton: NoPolicy`, and the program runs without the network;
  - the firmware's variables and the store's recovery client are lent only after a question to the user, asked every time.
- **Started from an `msh` script**, a program gets only the grants the script's `requires:` line names. A script with no `requires:` line runs with the session's authority. `data/skeleton.msh` in the shell suite names only `log`, so `skeleton` gets neither the system information nor the network.

The grants each kind of program gets (step 4 of the issue) are not tabulated here yet.

### How it is stopped

**Every stop is a kill.** Esc or Ctrl+C in the console, and `kill PID`, end the program at once, between two of its lines. It is given no notice and runs no code of its own. The kernel takes back its memory and its capabilities. A grant from the policy broker ends with the program.

**Not there today: a stop with notice.** A program cannot ask for time to finish a file or close a stream before it ends. A port that writes files must keep each write safe to cut off: a journal, or a file renamed into place once it is complete.

The console's keys and `kill` are the shell's, so a stop with notice is APP's to propose. It would need a new interface between the shell and the program. It is recorded in [205-APP-0195](../../issues/205-APP-0195-the-native-recorders-integration-checks.md) and not designed yet.

## Memory lent between two programs: the `lend` example

`lend` (205-APP-0195, step 2) lends pages from one program to another, end to end. One program plays both parts:

- **The owner** allocates 64 KiB, shares them (`mem::Pages::share`) and starts its borrower (`lend --borrow`), handing it an endpoint of its own in `SLOT_INIT`.
- **The lease** is a read-only child of the shared pages (`ipc::mint(shared, CAP_READ, …)`), sent with the reply to the borrower's call. The borrower maps it (`mem::Mapping`).
- **Taking it back** is `ipc::revoke(shared)`, which removes every child.

What it shows, round by round:

1. **Lent, written, taken back.** The borrower reads the counter and the pattern. The owner then writes a new counter, and the borrower reads the new one in the same pages: they are shared, not copied. After `revoke`, the borrower's slot is empty and its range reads zeros.
2. **The owner killed while it lends.** The borrower's next call fails (`Peer`, within about a second). Its slot still holds the lease, and the range still reads the owner's last bytes.

So a kill takes back nothing. A borrower keeps the pages it holds, unchanged, until it drops them or ends. An owner cannot take its pages back when it is killed, because a stop gives no notice (above). A port that must not leave data behind has two choices: lend only what may outlive it, or make the borrower drop the lease when its calls fail.

This is what the kernel does on the configuration where it was checked, not a guarantee. `tests/lend_host.rs` checks `lend`'s own parts, and the QEMU run is recorded in the issue.

## One camera, two readers

**Across programs: one reader only.** A second program cannot read a camera that another program has open. `video_gw` admits one owner per camera: `admit` in `video_gw/src/choices.rs` returns `busy`, and `mind:video@1.2.0`'s `open` says so. The `cameras` suite checks this with the synthetic cameras on x86 QEMU: a second `videostub` beside a running one gets "Busy".

**Within one program: covered.** One program can split a stream between a preview and a writer. `pixwin` keeps its source apart from its view ([pixel-window.md](pixel-window.md)).

**A second reader across programs is DRV's.** It is asked in [requests-DRV.md](../../issues/requests-DRV.md#a-second-reader-of-one-camera-apps-2026-12-16-for-205-app-0195). Until then, the only way is for the owner to relay its frames through pages it lends. The pieces exist (`mem::Pages::share`, a read-only `ipc::mint` and `ipc::revoke`), but they are not tried end to end as a relay yet. That is step 2 of the issue.

## Media formats (205-APP-0196)

What a native recorder finds for pictures, sound and files, format by format. Each line is present (with where it is, its bounds and its tests), a gap (with the track that owns it), or out of scope for now. See [205-APP-0196](../../issues/205-APP-0196-the-recorders-media-path.md).

| Need | Today | Where, bounds, tests | Status |
|---|---|---|---|
| A JPEG still, written | baseline 8-bit YCbCr 4:2:0, quality scaled as libjpeg scales it, a restart marker each row of 16×16 blocks | `libmind/src/jpeg.rs`; `tests/jpeg_host.rs` decodes what it writes | present |
| A JPEG read | baseline greyscale or YCbCr, any sampling, restart markers; progressive and 12-bit refused; a row of blocks at a time | `libmind/src/jpegdec.rs`; `tests/image_host.rs`, fuzzed | present |
| PNG | read only: greyscale, RGB, palette, 1 to 16 bits, not interlaced | `libmind/src/png.rs`; `tests/image_host.rs` | present (read); writing it: not needed by the recorder |
| A BMP still | written by `camera` | `camera/src/main.rs` | present, in `camera` only |
| Motion JPEG video | AVI with one Motion JPEG stream: the header first and again at the end, the `idx1` index after the frames | `libmind/src/avi.rs`; `tests/jpeg_host.rs`; used by `record` and `camera` | present |
| Sound in the same file | a 16-bit PCM stream (`01wb` chunks) beside the frames, any rate and channel count, in the file's order in `idx1` | `libmind/src/avi.rs` `Sound`, `Index::add_sound`; `tests/jpeg_host.rs` | present in the writer; no program records sound into it yet (0196 step 2) |
| A cut file repaired | a file cut before its index is read again chunk by chunk (`avi::scan`), up to the last whole chunk, and given its index and header | `libmind/src/avi.rs` `shape`, `scan`; `tests/jpeg_host.rs` (every cut point) | present in the writer; no program repairs a file yet (0196 step 2) |
| Segments, seeking and export | none: one file a recording | — | gap, APP's (0196 step 2) |
| PCM from a microphone | interleaved stereo 16-bit at the device's rate, one owner at a time, lost buffers counted | `idl/audio.wit` `record-read`, `libmind/src/audio.rs` | present |
| A time for each block of sound | none: a block has no time of its own; a program can only stamp it when it reads it | `idl/audio.wit` | gap, DRV's |
| A WAV file | 16 kHz mono, written by `hear` | `hear/src/lib.rs` `wav_bytes` | present, in `hear` only |
| Camera frames | pixels (`0x00RRGGBB`) with a sequence number and a time on the monotonic clock: when the frame was due, not when the camera took it. A Motion JPEG camera's frames are decoded by the gateway (video.wit 1.2), so a recorder encodes them again | `idl/video.wit` `read` and `frame` | present |
| A camera's Motion JPEG passed through, not decoded | none | `video_gw` | gap, DRV's (item 3 of the A733 recorder request in [requests-DRV.md](../../issues/requests-DRV.md#a733-recorder-camera-and-microphone-paths-2026-12-14)) |
| H.264 or H.265 | none, in software or hardware | — | out of scope until 0196 step 4 writes down the cost, the licence and the patents; a hardware engine (the A733's) is DRV's to bring up first |
| AAC | none | — | out of scope until 0196 step 4 |
| MP4 | none; AVI is the container today | — | out of scope until 0196 step 4 |

## What is checked, and where (MC-12.1)

**On the host:** `tests/skeleton_host.rs` checks `skeleton`'s parts that need no system:

- the argument's bounds;
- the clock, grant and answer lines;
- the ticks kept to the start.

**In QEMU:** the shell suite's `skeleton_check` (`tests/qemu_smoke.py`) runs:

- `skeleton 2` started by the user:
  - both clocks;
  - the system information lent and answering;
  - the network refused by the policy broker, with the shell's reason;
  - the camera lent: the shell holds the camera service, which is there with or without a camera;
  - two ticks about a second apart, and the end after at least 2000 ms;
- `data/skeleton.msh`: nothing lent;
- Ctrl+C, and `kill` of a background run: the program says no more, and `ps` no longer lists it.

The results on each configuration are in the issue's Progress section.

The same suite's `lend_check` runs `lend` (below): both rounds, the lease taken back, and the owner killed while it lends.

**Not checked:** the board, and frames read by `skeleton`. Only the `wm` suite's disk has the synthetic camera, and neither `skeleton` nor `pixwin`'s camera path is checked there yet.

## Not there yet

These are the issue's other steps:

- the table of grants per worker;
- one state with a console face and a window face;
- the system's counters and the storage choice, mapped to the interfaces a program can use.
