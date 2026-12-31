# 205-APP-0195 — The native recorder's integration checks: a minimal program's grants and lent memory, one camera for two clients, and a console and a window over the same state

**Type:** tools (`libmind/`, checks and examples) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-31) · **Blocked by:** — (the board is reserved for the Linux demonstration; hardware checks through MOB in an agreed window) · **Asked by:** the maintainer, through MOB (`requests-APP.md`, "A733 native recorder integration checks", 2026-12-14, first two points; `ALL/2026-12-14T2124Z-HUMAN-a733-recorder-work-and-demo-window.md` on `internal-dev-messages`) · **Roadmap:** G, H / 205 · **Constitution:** MC-3.1, MC-3.3, MC-11.5, MC-12.1, MC-12.3

## Problem

The external team's recorder port targets Linux today. It has a register-only trap and a synthetic memory ledger, which differ from `libmind/src/sys.rs` and from pages really lent. Before it runs natively, the team needs examples that show what a native program can rely on, and APP has to say which parts are there and which are gaps:

- a minimal program: its entry point, time, the log, cancellation, and a grant it was refused;
- memory lent between programs: mint, lend, read, take back, and the cleanup when the owner dies;
- a window's view that follows a camera another worker already reads, without opening the device again;
- the scope of each grant per worker: network, window, system information, camera;
- a console client and a window client of one recorder state, and how a launch picks the desktop, a text menu, the camera window or no view, and comes back to help on exit.

## Plan

1. **A minimal native program**, an example as small as a port's skeleton (`examples/`): `mind::entry`, the monotonic and wall clocks, `mind::println!` into the log, a cancellation by a key or by the shell, and a request the shell refuses (`REQUEST_*` without the user's yes), said as refused.
2. **Lent memory, end to end.** An example pair of programs where one mints pages, lends them read-only to the other, the other reads, the owner takes them back, and when the owner dies the borrower's mapping goes and it says so. A QEMU check runs it.
3. **One camera, two readers.** `video_gw` serves streams to its clients today. The check answers whether a second client gets the same camera's frames without opening the device again, and at what bound. If it cannot, that is a gap for DRV (`video_gw`) and KRN, recorded with the check that shows it.
4. **Grants per worker.** For each of network, window, system information and camera: what the shell lends, to whom, and what a worker started by the recorder gets. The result is a table in the guide, checked in QEMU where the grant exists.
5. **One state, two faces.** A console client and a window client of one small state service (`mind::tui` and a pixel window), and the supported way to choose the view at launch: a `data/` setting or an argument, as `wm.conf` does for the desktop ([000-APP-0178](../issues-done/000-APP-0178-wm-starts-by-itself-after-a-restart.done)). The grant and start-up persistence limits that turn up go to UPD.
6. **The system's counters and the storage choice** mapped to the interfaces a program can use (`sysinfo.wit`, the store). Missing ones are named.

## Acceptance criteria

- The examples build for x86-64 and aarch64, each with a QEMU check:
  - the minimal program and its refused grant;
  - the lent memory, the owner's death included;
  - the two faces of one state.
- The camera-for-two answer: a QEMU check with the synthetic source, then MOB's on the board with a real camera. A gap becomes a request to the owning track.
- A guide page (`docs/api`) for the port: what works, what is a gap and whose it is. Host, QEMU and board results are labelled apart (MC-12.1). Nothing planned is written as present (MC-12.3).
- UPD told of the grant and persistence limits found.

## Progress

**2026-12-16, steps 1 and 2 (the skeleton, and memory lent): on the branch `claude/wizardly-franklin-kec1a9`, checked in QEMU on x86 only.**

- **`skeleton`** (`skeleton/`) is the minimal program. It shows:
  - its entry;
  - the monotonic clock and its source, and the wall clock with the zone;
  - its log;
  - the system information, the network and the camera, each said as lent or not;
  - ticks kept to its start.

  The shell lends the camera whenever it holds the camera service, with or without a camera. Every stop is a kill with no notice. A stop with notice is APP's to propose (the guide says so). `tests/skeleton_host.rs` passes 4 of 4.
- **`lend`** (`lend/`) is the lent memory, end to end:
  - one program shares 64 KiB, starts its borrower and lends the pages read-only;
  - the borrower sees the owner's later write in the same pages;
  - `ipc::revoke` takes them back, after which the borrower's slot is empty and its range reads zeros;
  - lent again, the owner is killed.

  `tests/lend_host.rs` passes 4 of 4.
- **Found: before ABI 48 a kill took back nothing.** The plan expected the borrower's mapping to go when the owner dies. Up to ABI 47 it did not: the borrower's call failed with `Peer` within about a second, but its slot still held the lease and its range still read the owner's last bytes. KRN's rule, [205-KRN-0396](../issues-done/205-KRN-0396-memory-lent-by-a-task-that-dies.done) (ABI 48), revokes a dead owner's leases as `CAP_REVOKE` would. `lend_check` now asserts that: after the kill, slot 21 is empty and the range reads zeros. It fails without 0396, so it lands in the same round, after it. The guide says the same, with the earlier behaviour named.
- **QEMU (TCG, no KVM) in this session's container, x86-64, 4 CPUs.** The shell suite passed whole, with `skeleton_check` and `lend_check`:
  - `skeleton 2` from the user: both clocks, the system information answering, the network refused by the policy broker (`NoPolicy`), the camera lent, two ticks and its end;
  - `data/skeleton.msh`: nothing lent;
  - Ctrl+C and `kill`;
  - `lend`'s two rounds and the owner's death: `Peer` after 913 ms, slot 21 still holding the lease, the owner's bytes.

  Not yet run: the gate's machines, and aarch64.
- **With KRN's 0396, the assertion holds (2026-12-16).** This was checked in a scratch merge of this branch at 31ed8c12f with KRN's `claude/205-KRN-0396-leases-of-an-ended-owner` at ddd16091f. The merge was never pushed.
  - Built locally with `./02_build.sh`: build exit 0.
  - The x86 shell suite ran in QEMU (TCG, 4 CPUs) in this session's container: 23 PASS, 2 SKIP, suite exit 0. The two skipped checks need fixtures that `scripts/x86_fixtures.sh` builds: `secret_stub` and `storewrite_stub`.
  - `lend_check`: "the owner killed: the borrower saw it end (Peer) after 818 ms, its lease revoked: slot 21 empty, the range reading zeros".
  - The landing request names this, and must merge after KRN's 0396 in the same round.
- **The lease goes shortly after the owner's end is told, not before (2026-12-24).** One run of the shell suite failed here (QEMU x86-64 without KVM, 4 CPUs): the borrower's call answered `Peer` after 203 ms, and its slot still held the lease at that moment.
  - Why, by the code: the kernel takes a dead task's leases back in `reap` (`kernel/src/scheduler.rs`), when it clears the task away, and a caller is told of the end before that.
  - The example's borrower now waits for its slot to empty, 5 s at most (1 s at first; KRN's bound of 000-KRN-0440 is 50 ms and a tick, slower in QEMU on a loaded machine), and says how long it took; `lend_check` still demands an empty slot and zeros. The next run passed with 0 ms, so a late lease has not been seen with the new code.
  - KRN is told, as what a borrower may count on is its to say.
- **The guide** is [docs/api/native-port.md](../docs/api/native-port.md). Its media table is 205-APP-0196's.
- **Still to do:**
  - the aarch64 build and run of both;
  - steps 4 and 5 (step 6: below);
  - step 3's two-reader check once DRV gives a form;
  - UPD told of the limits.

**2026-12-16, step 3 (one camera, two readers): answered from the code and a check that exists. No new check yet.**

- **Across programs, a second reader is refused today.** `video_gw` admits one owner per camera. `admit` in `video_gw/src/choices.rs` returns `Busy` while another task holds the camera, and `mind:video@1.2.0`'s `open` says the same. The `cameras` suite already shows it with the synthetic cameras on x86 QEMU (`cameras_suite` in `tests/qemu_smoke.py`): beside a running `videostub 0 15`, a second `videostub 0 1` gets "Busy". The gate runs that suite in its "keys, shell, tools" group. So the bound is one reader per camera; no second program gets the frames without the owner's help.
- **Within one program it is covered.** The pixel window ([205-APP-0194](../issues-done/205-APP-0194-a-pixel-window-for-the-recorder.done)) keeps the source apart from the view: a view closes and opens again while the source goes on, so a preview and a writer in one program share one stream. Its QEMU check uses the synthetic source only. The camera path is not checked in QEMU yet.
- **The gap is DRV's.** It is taken as [205-DRV-0166](../issues-done/205-DRV-0166-a-second-reader-of-one-camera.done), next to item 3 ("Video contract") of the A733 recorder request. KRN is not asked for anything yet. The pieces an owner would need to relay its frames already exist: `mem::Pages::share`, a read-only `ipc::mint` and `ipc::revoke`. Step 2's check is where they are tried end to end; until then nothing here says the relay works (MC-12.3).
- **Still to do for step 3:** the check of two readers once DRV gives a form, first in QEMU with the synthetic source, then MOB's check on the board.

**2026-12-16, steps 4 and 5 (grants passed on, and one state with two faces): written, and checked on x86 QEMU in part.**

- **Step 4, the table.** The guide's "Grants passed on" section ([docs/api/native-port.md](../docs/api/native-port.md)) says, for system information, network, window and camera, what the shell lends, what a copy passed to a second program or a worker does, and when it ends. It was read from the services' code at this revision (`netpolicy`, `windows`, `video_gw`, the shell's lending):
  - a network grant is bound to a PID, and the broker revokes every copy when that PID ends;
  - each window belongs to the PID that opened it;
  - a camera has one owner PID at a time.
- **Step 4, the check.** `skeleton --pass` starts a second program through the loader (`begin`, `grant`, `commit`) and passes it copies of the system information and the camera. Each answers there, and the second keeps running after the first is killed. The shell suite checks it.
- **Step 5, `faces`** (`faces/`, `tests/faces_host.rs`). One program owns the state, and each face is a program of its own: a text face (`mind::tui`) and a window face (a pixel window). Every 100 ms a face calls the owner. The view comes from `--view`, else from `data/faces.conf`, else it is `text`. The shell suite's `faces_check` runs it with `--auto`, then in the background with each face killed.
- **Found: `process::watch` does not cover a program the loader started.** It covers only a task its caller spawned. In the shell suite on x86 QEMU, at 1ae0a7b52, both faces logged "ITS END NOT WATCHED". `faces` now asks the loader for each face's exit notice before the commit (`loader::watch`, loader 1.11; 11f6e968e). The guide says so.
- **QEMU (TCG), x86-64, 4 CPUs, the maintainer's i9 through Effector, at 1ae0a7b52:**
  - `skeleton` with `--pass` and `lend` passed: the borrower saw the owner end (`Peer`) after 811 ms, and slot 21 still held the lease;
  - `faces_check` failed: the ends were not watched (above), and the check's `ps` assertion failed although the listing it printed held neither face.
- **The `ps` assertion was the check's own error.** The harness counts "PID n" in a command's output from the shell's PID (`to_ordinal`), but `ps`' rows keep real PIDs. So the faces' ordinals 13 and 14 matched `video_gw` and `tpm`. The check makes them real first (aac98df42).
- **At 11f6e968e on the i9,** the owner's `--auto 8` run gave the prompt back before its "ENDED AFTER 8 S" line, once, and the serial log held no later line of it. Not seen in this session's container. The check now shows the owner's own log and `ps` if it happens again.
- **QEMU (TCG), x86-64, 4 CPUs, this session's container, at aac98df42:** the shell suite passed whole, `faces_check` included:
  - the `--auto` run: each face changed the state once and showed the other's change, 23 frames counted while it recorded, the faces gone with the owner;
  - in the background, each face killed and named by the owner (`loader::watch`), which ended with none left;
  - `data/faces.conf`'s `view = none`.
- **QEMU (TCG), 4 CPUs, the maintainer's i9 through Effector, at aac98df42** (one operation: the x86-64 shell suite, then the aarch64 build and its shell suite):
  - x86-64: the shell suite passed whole, 23 PASS lines in 195 s. `lend`: the borrower saw the owner end (`Peer`) after 716 ms. `faces`: 22 frames counted while it recorded;
  - aarch64: the shell suite passed whole, 22 PASS lines in 128 s, `skeleton --pass`, `lend` and `faces` included. `lend`: `Peer` after 306 ms. `faces`: 20 frames;
  - both still saw slot 21 hold the lease after the owner's kill, as ABI 47 does (see "Found" above for ABI 48);
  - the early prompt seen once at 11f6e968e did not come back in either run.
- **UPD told** (`UPD/2026-12-16T1716Z-APP-grant-and-persistence-limits-a-native-port-meets.md` on `internal-dev-messages`, with a correction of its point 5): every stop is a kill; grants are per launch; a network grant and, from ABI 48, memory lent die with their program; settings in `data/` are read on any boot volume and changed only on one that can be written; a start at boot only through `/autorun.msh` or a program that already starts.
- **Not run yet:** a worker holding a grant, and the network passed on where the policy grants it.

**2026-12-16, step 6 (the counters and where a recording is written): mapped from the interfaces, in the guide. Read from `idl/` and the shell's grants at this revision; nothing measured.**

- **The guide's two new sections** in [docs/api/native-port.md](../docs/api/native-port.md): "The system's counters" and "Where a recording is written". Each line names the interface, the grant to ask for, and present or gap.
- **Present:**
  - processor time, memory and messages per task, and the machine's load (`sysinfo.wit` 4.2, `REQUEST_SYSINFO`);
  - frames by their sequence (`video.wit` 1.2) and sound lost (`audio.wit` `overflows`);
  - a card's counters (`REQUEST_NET_COUNTERS`), the log's drops and the battery.
- **Gaps, each with its owner:**
  - temperature: no interface reads a sensor (DRV, already asked in the A733 counters request);
  - accelerator use and fallback: `nn.wit` 1.0 names no device (DRV and NRL, the same request);
  - frames lost upstream are not told apart from frames the reader missed (DRV, item 2 of the camera paths request);
  - bytes read and written per task: none (STO for the store, KRN for `vfs_server`);
  - transfers in flight: none.
- **Where a program writes:**
  - a named directory (`REQUEST_FILE`);
  - the user's files (`REQUEST_FILES`);
  - its own directory (`REQUEST_OWN`);
  - the store (`REQUEST_BLOCKSTORE`).

  Not there:
  - a second disk: `vfs_server` mounts only the boot disk's volumes, `MIND MODELS` and `ram`;
  - a call that lists volumes;
  - a volatile flag on a volume;
  - a quota per program.

  The archive's contract is STO's (307-STO-0062, 307-STO-0063), and the guide points there.
- **Still to do for step 6:** nothing in APP's code. The gaps wait on their owners; the guide is corrected when they answer.

**2026-12-31, step 3 (one camera, two readers): `camera` and `pixwin` follow a camera that another program holds.**

- DRV's `video.wit` 1.3 `follow` ([205-DRV-0166](../issues-done/205-DRV-0166-a-second-reader-of-one-camera.done)) is in `main` since round 263.
- **`pixwin -c n`**, the view: `open` answers `busy`, so it follows, at the owner's size and rate, and ends with the stream.
- **`camera`**, the application and the command line: the same, and it goes on after the owner. A video or a recording taken beside it ends whole when the owner's stream ends. The application then looks for the owner's next stream for 2 s, so that it does not take the camera from a recorder that closes it to change its size, and only then opens the camera itself.
- **The check:** `cameras_beside_check` in the `cameras` suite, with the synthetic cameras:
  - beside a recording of 25 s, a still that asked for another size comes at the recording's, and is the pattern's frame of its number exactly;
  - a recording of 60 s started beside it ends whole with it;
  - the application shows it, keeps a photo, leaves the size alone, and has the camera to itself once it is free;
  - beside another recording, `pixwin`'s window in `wm` shows the pattern;
  - both recordings keep their rate.
- **QEMU** (TCG, x86-64, 4 CPUs, this session's container, 2026-12-31): the suite `cameras` passed whole, this check with it. Beside 250 frames recorded came a still of the same stream (frame 19) and a recording of its 206 frames. AArch64 not run.
- **Still to do for step 3:** a real camera with these two programs on a board, MOB's. DRV's run of 2026-12-30 on the A733 had two readers of a real camera, both its test program.

## Related

- [205-APP-0194](../issues-done/205-APP-0194-a-pixel-window-for-the-recorder.done) and [205-APP-0196](../issues-done/205-APP-0196-the-recorders-media-path.done): the same request's other parts.
- MOB's "A733 native recorder acceptance on the cardless board" in [requests-MOB.md](requests-MOB.md#a733-native-recorder-acceptance-on-the-cardless-board-2026-12-14).
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
