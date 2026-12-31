# A native program for a port: the `skeleton` example, and what a port can rely on

**Issue:** [205-APP-0195](../../issues-done/205-APP-0195-the-native-recorders-integration-checks.done) · **Program:** [`skeleton/`](../../skeleton/src/main.rs) · **Interfaces:** the system calls `CLOCK` and `LOG` ([README](README.md)), `idl/rtc.wit`, `idl/sysinfo.wit`, the launch requests in `libmind/src/process.rs` · **Constitution:** MC-3.1, MC-3.3, MC-11.5, MC-12.1, MC-12.3

This page is for a team that ports a program written for Linux, such as the external team's video recorder, to MIND Core. It says what a native program can rely on today, what is a gap, and whose the gap is. The recorder's own control interface belongs to that team, and this page names none of it. The window side has its own page: [pixel-window.md](pixel-window.md). How such a program is built outside this repository, signed and installed: [outside-package.md](outside-package.md).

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

What a program can pass on of its grants, to a second program or to a worker, is in [Grants passed on](#grants-passed-on-a-second-program-and-a-worker-step-4) below.

### How it is stopped

**Every stop is a kill.** Esc or Ctrl+C in the console, and `kill PID`, end the program at once, between two of its lines. It is given no notice and runs no code of its own. The kernel takes back its memory and its capabilities. A grant from the policy broker ends with the program.

**Not there today: a stop with notice.** A program cannot ask for time to finish a file or close a stream before it ends. A port that writes files must keep each write safe to cut off: a journal, or a file renamed into place once it is complete.

The console's keys and `kill` are the shell's, so a stop with notice is APP's to propose. It would need a new interface between the shell and the program. It is recorded in [205-APP-0195](../../issues-done/205-APP-0195-the-native-recorders-integration-checks.done) and not designed yet.

## Grants passed on: a second program and a worker (step 4)

A recorder may split its work in two ways.

- **A second program,** started through the loader as the shell starts one: `loader::begin`, then `loader::grant` for each slot passed, then `loader::commit`. `skeleton --pass` does this.
  - Any program may start one.
  - It passes only copies of capabilities it holds, into the 24 launch slots. Nothing else reaches the second program, whatever its request note asks.
- **A worker** (`mind::process::start_worker`, the system call `WORKER_START`): a copy of the same program on another CPU, in an address space of its own. It holds exactly the capabilities passed to it.
  - A program the owner names in `data/memory.conf` may start workers: the loader then starts it with `SPAWN_WORKERS`. One that asks `more::WORKER` in its request note may start a single one (000-KRN-0448).
  - At most one live worker per online CPU, and two on a machine with one CPU.
  - A worker ends when its creator ends.
  - `mind::apart` has one read a file from outside with nothing but its bytes (259-APP-0335), `gallery` a video's pictures one after another (267-APP-0336), and `read` has one read and draw a text for as long as it is open, with the files, the window and the keys left to the program (266-APP-0337); `calc` is the shortest example.

What each grant does when it is passed on, read from the services' code at this revision:

| Grant | The shell lends it | A copy passed on | It ends | Checked in QEMU |
|---|---|---|---|---|
| System information (`SLOT_SYSINFO`) | to a program that asks for it (`REQUEST_SYSINFO`) | answers the second program or the worker as it answers the first | with the holder | the shell suite's `skeleton --pass`: lent to the second program, which reads it |
| Network (`SLOT_NETWORK`) | through the policy broker, as a grant bound to the program's PID; refused (`NoPolicy`) where the policy names no such program. `wm` cannot lend it, so such a program starts in the shell's window | works while the program it was bound to lives | when that program ends, the broker revokes every copy and closes their sockets (`netpolicy`, `end`) | only the refusal: the suite's policy has no line for `skeleton`, so neither program has the network |
| Window (`SLOT_WINDOW`) | a copy of the shell's window client, to a program that asks for one (`REQUEST_WINDOW`) and to any program that is not a console one started from the shell's window under `wm` | opens windows of its own. Each window belongs to the PID that opened it, at most 8 a PID | a window ends with the PID that opened it (`windows`, `expire`). The copy itself is not tied to the first program | the shell suite's `faces`: the window face, a second program, opens its own window |
| Camera (`SLOT_CAMERA`) | the shell's camera client, to a program that asks for it (`REQUEST_CAMERA`) where the camera service runs | either program may open a camera. A camera has one owner at a time, so a second open of it is refused as busy; up to 3 more programs may follow its stream (`video.wit` 1.3 `follow`) | a stream closes when its owner's PID ends (`video_gw`), and its followers are told | the shell suite's `skeleton --pass`: the second program's camera answers (no camera on that disk) |

A worker holds the copies it was given under the same rules. The windows it opens and the streams it reads are its own PID's.

**Not checked:** a worker holding any of these, and the network passed on where the policy grants it.

## One state, two faces: the `faces` example (step 5)

A port often shows one state twice: in a text menu and in a window. `faces` (205-APP-0195, step 5) shows how that is done here: the state lives in one program, and each face is a program of its own that asks for it.

```text
faces [--view text|window|both|none] [--auto] [SECONDS]
```

- **The owner.** `faces` holds a recorder-like state: recording or stopped, the frames counted while it records (10 a second), and a revision that grows with each change. It creates an endpoint and starts each face through the loader. A face gets:
  - a copy of that endpoint, badged 1 for the text face and 2 for the window face, in `SLOT_INIT`;
  - for the window face, and for the text face with `--view both`, a copy of the owner's window client.

  Before each commit the owner asks the loader to send that face's exit notice to the same endpoint (`loader::watch`, loader 1.11). `process::watch` does not do here: it covers only a task its caller spawned, and the loader spawns the faces. Its first version used it, and in x86 QEMU both faces started with their ends not watched.
- **The faces.** Every 100 ms a face calls the owner: `get`, or `toggle` when R was pressed, or `close` for Q or Esc. The answer is the state in two words: the revision and the recording bit, then the frames. A face draws again only when the state it gets differs from the one it shows. The text face draws with `mind::tui` on its own screen (`fg PID` shows it) or in a text window. The window face draws in a pixel window.
- **The owner decides.** It knows a face by the badge of its call. It changes the state, logs the change and which face asked for it, and logs the first time each face shows a new revision. A face holds no state of its own.
- **Ends.** A face that closes or ends is reported by its exit notice, and the owner ends when no face is left. When the owner ends, or after `SECONDS`, each face's next call fails and the face ends.
- **The view** comes from `--view`, else from `data/faces.conf` (a line `view = text|window|both|none`), else it is `text`. `none` starts no face and logs the state each second.
- **The window face needs the window broker's client.** Started from the shell's window under `wm`, `faces` is lent it. Without it, `faces` says so and starts no window face.

What a port can take from it:
- the state in one place, and its faces as clients that only ask;
- a face that fails or is closed does not take the state with it;
- a face needs only the endpoint and its screen.

## Memory lent between two programs: the `lend` example

`lend` (205-APP-0195, step 2) lends pages from one program to another, end to end. One program plays both parts:

- **The owner** allocates 64 KiB, shares them (`mem::Pages::share`) and starts its borrower (`lend --borrow`), handing it an endpoint of its own in `SLOT_INIT`.
- **The lease** is a read-only child of the shared pages (`ipc::mint(shared, CAP_READ, …)`), sent with the reply to the borrower's call. The borrower maps it (`mem::Mapping`).
- **Taking it back** is `ipc::revoke(shared)`, which removes every child.

What it shows, round by round:

1. **Lent, written, taken back.** The borrower reads the counter and the pattern. The owner then writes a new counter, and the borrower reads the new one in the same pages: they are shared, not copied. After `revoke`, the borrower's slot is empty and its range reads zeros.
2. **The owner killed while it lends.** The borrower's next call fails (`Peer`, within about a second). The kernel takes the lease back as `revoke` does: the borrower's slot is empty and its range reads zeros. It does so as it clears the ended task away, which may come after that answer: right after `Peer` the borrower was seen still holding the lease once (QEMU x86-64 without KVM, 4 CPUs, 2026-12-24). So the borrower waits for its slot to empty, 1 s at most, and says how long it took.

So an owner's end, by exit or by kill, takes back what it lent (ABI 48, [205-KRN-0396](../../issues-done/205-KRN-0396-memory-lent-by-a-task-that-dies.done)). The owner needs no code of its own for that, and could run none, since a stop gives no notice (above). A borrower must expect its range to turn to zeros at any time, and must not take zeros for data: a call that fails with `Peer` tells it why. Before ABI 48, a kill took back nothing: the borrower kept the lease and the owner's last bytes.

This is what the kernel does on the configuration where it was checked, not a guarantee. `tests/lend_host.rs` checks `lend`'s own parts, and the QEMU run is recorded in the issue.

## One camera, two readers

**Across programs: one owner.** A second program cannot open a camera that another program has open. `video_gw` admits one owner per camera: `admit` in `video_gw/src/choices.rs` returns `busy`, and `open` in `idl/video.wit` says so. The `cameras` suite checks this with the synthetic cameras on x86 QEMU: a second `videostub` beside a running one gets "Busy".

**Within one program: covered.** One program can split a stream between a preview and a writer. `pixwin` keeps its source apart from its view ([pixel-window.md](pixel-window.md)).

**A second reader across programs** follows the owner's stream: `video.wit` 1.3 `follow` ([205-DRV-0166](../../issues-done/205-DRV-0166-a-second-reader-of-one-camera.done)), at the owner's size and rate, 3 followers at most. Two programs show how to use it ([205-APP-0195](../../issues-done/205-APP-0195-the-native-recorders-integration-checks.done)):

- **`pixwin -c n`**, a view beside a recorder: `open` says `busy`, so it calls `follow`, takes the size and rate from the answer and reads as it would its own stream (`Feed::open` in `pixwin/src/main.rs`). It ends with the stream.
- **`camera`**, which goes on when the owner closes: a `read` that answers `not-open` ends what it was recording, then it looks for the owner's next stream for 2 s and only after that opens the camera itself (`Cameras::again` in `camera/src/stream.rs`). Without that wait a preview would take the camera from a recorder that closes it to change its size.

The `cameras` suite's `cameras_beside_check` runs both beside a recording, with the synthetic cameras.

## Media formats (205-APP-0196)

What a native recorder finds for pictures, sound and files, format by format. Each line is present (with where it is, its bounds and its tests), a gap (with the track that owns it), or out of scope for now. See [205-APP-0196](../../issues-done/205-APP-0196-the-recorders-media-path.done).

| Need | Today | Where, bounds, tests | Status |
|---|---|---|---|
| A JPEG still, written | baseline 8-bit YCbCr 4:2:0, quality scaled as libjpeg scales it, a restart marker each row of 16×16 blocks | `libmind/src/jpeg.rs`; `tests/jpeg_host.rs` decodes what it writes | present |
| A JPEG read | greyscale or YCbCr, any sampling, restart markers; baseline (`decode`) and progressive (`progressive`, or `preview` for an eighth of its size); 12-bit refused; a row of blocks at a time | `libmind/src/jpegdec.rs`; `tests/image_host.rs`, `tests/progressive_host.rs`, fuzzed | present |
| PNG | read only: greyscale, RGB, palette, 1 to 16 bits, interlaced or not | `libmind/src/png.rs`; `tests/image_host.rs` | present (read); writing it: not needed by the recorder |
| A BMP still | written by `camera` | `camera/src/main.rs` | present, in `camera` only |
| Motion JPEG video | AVI with one Motion JPEG stream: the header first and again at the end, the `idx1` index after the frames | `libmind/src/avi.rs`; `tests/jpeg_host.rs`; used by `record` and `camera` | present |
| Sound in the same file | a 16-bit PCM stream (`01wb` chunks) beside the frames, any rate and channel count, in the file's order in `idx1` | `libmind/src/avi.rs` `Sound`, `Index::add_sound`; `tests/jpeg_host.rs`; `camera -a` records the microphone into it (`tests/camera_host.rs`, the `cameras` suite in x86 QEMU) | present |
| A cut file repaired | a file cut before its index is read again chunk by chunk (`avi::scan`), up to the last whole chunk, and given its index and header | `libmind/src/avi.rs` `shape`, `scan`; `tests/jpeg_host.rs` (every cut point); `camera -f` repairs a recording (the `cameras` suite: one killed after about 4 s) | present |
| Segments, seeking and export | `camera -g seconds` records into AVI segments beside a text list (`MIND RECORDING 1`: each segment's first frame, frames, first sample, samples, bytes), a line flushed as each one is whole; a picture found by time through the list and the segment's index; a part exported by copying whole segments; a list repaired after a cut | `camera/src/segments.rs`; `tests/camera_host.rs`; the `cameras` suite in x86 QEMU (3 segments of 10 frames and 48 000 samples, the picture at 1.5 s, an export, a list repaired after a kill); the list's format is `camera`'s, not a library's yet | present, in `camera` |
| PCM from a microphone | interleaved stereo 16-bit at the device's rate, one owner at a time, lost buffers counted; only for a client with the capture badge (`audio.wit` 1.4, 205-DRV-0165); a recording goes on when the service is started anew, the gap told as lost sound (1.5, 000-DRV-0191) | `idl/audio.wit` `record-read`, `libmind/src/audio.rs` | present |
| A time for each block of sound | none: a block has no time of its own; a program can only stamp it when it reads it | `idl/audio.wit` | gap, DRV's |
| A WAV file | 16-bit PCM at the microphone's rate, its lengths completed when the recording stops or, after a cut, at the next start; 16 kHz mono for speech | `rec/src/wav.rs`, `tests/rec_host.rs`; `hear/src/lib.rs` `wav_bytes` | present, in `rec` and `hear` |
| Sound packed without loss | FLAC (RFC 9639), 16-bit, one channel or two, written a block at a time and read | `libmind/src/flacenc.rs`, `flac.rs`; `tests/flacenc_host.rs`, `tests/flac_host.rs`; used by `rec` | present; not in an AVI |
| Speech packed small | Opus's speech part (SILK, wide band) in Ogg, written; all of Opus read | `libmind/src/opus_enc.rs`, `opus.rs`, `opus_ogg.rs`; `tests/opusenc_host.rs`, `tests/opus_host.rs`; used by `rec` | present; not in an AVI |
| Camera frames | pixels (`0x00RRGGBB`) with a sequence number and a time on the monotonic clock: when the frame was due, not when the camera took it. A Motion JPEG camera's frames are decoded by the gateway (video.wit 1.2), so a recorder encodes them again | `idl/video.wit` `read` and `frame` | present |
| A camera's Motion JPEG passed through, not decoded | none | `video_gw` | gap, DRV's (item 3 of the A733 recorder request in [requests-DRV.md](../../issues/requests-DRV.md#a733-recorder-camera-and-microphone-paths-2026-12-14)) |
| H.264 or H.265 | none, in software or hardware. The A733's engine encodes both up to 4K at 30 frames/s, by its datasheet; mainline Linux has no driver for it | [knowledge/28](../../knowledge/28-video-and-sound-codecs-for-the-recorder.md) | gap, DRV's: the engine's bring-up ([requests-DRV.md](../../issues/requests-DRV.md#a733-recorder-media-acceleration-and-counters-2026-12-14)). No software encoder: the usable ones are GPL, and the patent pools are the maintainer's question ([issues-human §26](../../issues-human/README.md#26-patent-pools-for-h264-h265-and-aac-may-mind-core-ship-them-and-in-what-form-a-legal-question)) |
| AAC | none; the A733's engine has no sound codec | [knowledge/28](../../knowledge/28-video-and-sound-codecs-for-the-recorder.md) | out of scope: sound stays PCM. Opus is the royalty-free choice; AAC waits on [issues-human §26](../../issues-human/README.md#26-patent-pools-for-h264-h265-and-aac-may-mind-core-ship-them-and-in-what-form-a-legal-question) |
| MP4 | none is written; AVI is the container today. `mind::mp4` reads the sound of an M4A for `play` | [knowledge/28](../../knowledge/28-video-and-sound-codecs-for-the-recorder.md) | out of scope until a compressed stream exists; then MP4 (ISO/IEC 14496-12, a paid text) or Matroska (RFC 9559) |

## The system's counters (step 6)

What a native recorder can measure today, through which interface, and the grant it asks for (`mind::request!`). Read from the interfaces in `idl/` at this revision, not measured on the board. "Gap" names the track that owns the missing piece.

| Cost | Per process | Per camera or device | How | Status |
|---|---|---|---|---|
| Processor time | the task's `run-ns`, `runs`, `ticks`, its CPU and whether it was throttled | — | `sysinfo.wit` 4.2 `tasks`; `REQUEST_SYSINFO` | present |
| The machine's load | — | each CPU's busy and idle time; a history of samples (busy share, interrupts, calls, messages, switches, memory used, tasks) | `sysinfo.wit` `cpus`, `history`, `load`; `REQUEST_SYSINFO` | present |
| Memory | the task's image, stack, screen, heap and `shared` (other owners' pages it maps), its kernel pages | the kernel's memory by use; `pool`, the machine's pages free for programs | `sysinfo.wit` `tasks`, `memory`, `pool`; `REQUEST_SYSINFO` | present |
| Frames | — | the frame's `sequence` since the stream opened, and when it was due; a jump in `sequence` is frames the reader did not take | `video.wit` 1.2 `read`, `frame`; `REQUEST_CAMERA` | present; the frames the camera or the USB path lost are not told apart from the frames the reader missed: gap, DRV's (item 2 of the [camera paths request](../../issues/requests-DRV.md#a733-recorder-camera-and-microphone-paths-2026-12-14) measures drops per channel; no interface counts them) |
| Sound lost | — | capture buffers lost to overflow since capture started | `audio.wit` `overflows`; `SLOT_AUDIO`, lent to every program (the capture itself needs `more::MICROPHONE`, 205-KRN-0429) | present |
| Messages | the task's calls, sends and receives | each endpoint's messages, busy answers and timeouts | `sysinfo.wit` `tasks`, `endpoints`; `REQUEST_SYSINFO` | present |
| File and disk I/O | none: no bytes read or written per task | the store's blocks, bytes, used and damaged sectors (`blockstore.wit` `stat`); a volume's size and free space (`vfs.wit` `volume`) | — | gap per task, STO's for the store and KRN's for `vfs_server` |
| Transfers in progress | none | none | — | gap: what a recorder has in flight is its own count today |
| The network | — | a card's frames sent, received and dropped, its interrupts | `net.wit` 1.3 `counters`; `REQUEST_NET_COUNTERS` | present |
| The log | — | records dropped from the ring and suppressed | `log.wit` `state`; `REQUEST_LOG` | present |
| Temperature | — | none: no interface reads a sensor | — | gap, DRV's (asked in [requests-DRV.md](../../issues/requests-DRV.md#a733-recorder-media-acceleration-and-counters-2026-12-14)) |
| Accelerator use and fallback | — | the model service's budget and use per session (`nn.wit` 1.0 `usage`, `status`), on the processors only: it names no device and no fallback | `REQUEST_NN` | gap, DRV's and NRL's (the same request) |
| The battery | — | its status, on machines that have one | `battery.wit` `status`; `REQUEST_BATTERY` | present |

**A counter that is absent is not zero.** A request the service refuses answers `denied` or `unavailable` (`sysinfo.wit` `error`), and a slot left empty means the grant was not lent. A recorder shows such a counter as unavailable, not as 0.

**How old a sample is.** `sysinfo.wit`'s samples carry no time of their own. A recorder stamps a sample when it reads it (`mind::time::monotonic_ns`). `history` keeps a fast and a slow series; `load` gives `fast-ms` and `slow-ms`, their spacing.

## Where a recording is written (step 6)

What a program may write, and how it asks. The durable archive itself, with its space, quota and recovery, is STO's: [307-STO-0062](../../issues-done/307-STO-0062-a-recorders-archive-in-the-store.done) for the contract and [307-STO-0063](../../issues/307-STO-0063-the-recorders-archive-on-the-a733.md) for the A733.

| Where | How it is lent | What survives | Space |
|---|---|---|---|
| The files of every volume, to read | `SLOT_VFS`, filled for every program; it writes nothing | — | — |
| One directory the user names | `REQUEST_FILE`: the directory of the file in its first argument, or the directory named (260-APP-0185); `ram:` without either. Writable where the user may write: `ram:`, `log:` and `data/` | `data/` and `log:` survive a restart; `ram:` never does | `vfs.wit` `volume`: the volume's size and free space |
| The user's files | `REQUEST_FILES`: the shell's own client, writing on `ram:`, `log:` and in `data/`. `camera` and `record` ask for it | as above | as above |
| Its own directory | `REQUEST_OWN`: `system/own/<name>/` on the boot volume, or `own:<name>/` in the block store where the owner's `store.txt` says `own store` (311-KRN-0237; the program sees no difference but the store's bound on a file, 64 MiB), made at each start, reached by no other program; only for a program run by its name from the booted slot, the volume's root or `data/apps/` (000-KRN-0170) | survives a restart | the boot volume's free space; no quota per program yet |
| The store | `REQUEST_BLOCKSTORE`, or `REQUEST_BLOCKSTORE_READ` to read only; files over the store through `storefs` (`vfs.wit` 2.6 over `fs/<volume>`) | as the store's durability says (`blockstore.wit` `stats`) | `blockstore.wit` `stat` |

**Not there today:**

- **A second disk.** `vfs_server` mounts the boot volume, its `log` partition, a disk labelled `MIND MODELS` (read-only) and `ram`. A volume on another disk, such as separate media for the archive, is mounted by none of them. The store is the route STO is shaping for it (307-STO-0062).
- **A list of volumes.** `vfs.wit` opens a volume by name and has no call that lists them. A program knows the names above.
- **A RAM volume told apart** by the interface: `vfs.wit`'s `volume` gives no "volatile" flag. A program knows `ram:` by its name. The store's `durability` says it for the store.
- **A quota.** Neither the boot volume nor `ram:` bounds one program's share.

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

The same suite's `skeleton_check` also runs `skeleton --pass`: the first program passes the system information and the camera to a second, which reads both. The first is killed, the second goes on, and once it is killed too `ps` lists neither.

`tests/faces_host.rs` checks `faces`' arguments, the view chosen and the state's two words. The shell suite's `faces_check` runs:
- `faces --view both --auto 8`: both faces start, each in a window. Each changes the state once by itself, the other face shows the change, the owner ends after 8 s with the frames counted between the changes, and then `ps` lists neither face;
- `run faces --view both 60 &`, then each face killed: the owner names each end, and ends when none is left;
- `data/faces.conf` with `view = none`, then `faces 3`: no face, and the state logged each second.

**On a board:** `camera` and `pixwin` followed a real camera that another `camera` held, on the A733 (DRV's run, 2026-12-31).

**Not checked:** frames read by `skeleton`, and the other examples on a board.

## Not there yet

Every step of the issue has a section above. Not run:

- the check of a followed camera on aarch64 in QEMU;
- `faces`' window face shown by `wm`;
- the network passed on to a second program, and a worker thread that holds a grant.
