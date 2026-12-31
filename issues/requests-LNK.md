# Requests for the MIND Link track (LNK), not numbered yet

**Owner:** MIND Link track · **Status:** empty (2026-12-30) (before: MOB's parser request for `get`, 2026-12-14, is [000-LNK-0067](000-LNK-0067-a-program-over-the-cable-gets-its-parser.md); MOB's stale STOP after a reboot, 2026-12-13, is [000-LNK-0065](../issues-done/000-LNK-0065-a-run-that-a-restart-ended-is-lost-once.done), and its foreground shell wait, 2026-12-12, [000-LNK-0066](../issues-done/000-LNK-0066-a-machine-whose-shell-is-busy-is-not-lost.done); the kernel session's request of 2026-12-10, with MOB's qualification, is [205-LNK-0058](../issues-done/205-LNK-0058-link-files-on-a-live-boot.done); its two requests of 2026-11-08 are [100000-LNK-0038](100000-LNK-0038-link-over-the-boards-console-uart.md) and [800-LNK-0039](../issues-done/800-LNK-0039-effector485-as-the-effector-agents-engine.done)) · **Recorded by:** the tools track (APP), 2026-10-30

**Owner:** MIND Link track · **Status:** open (DEV's `Store::open` stale VFS handle drop before `File::open`, 2026-12-30; MOB's parser request for get, 2026-12-14, stale STOP after reboot, 2026-12-13, and foreground shell wait, 2026-12-12) (before: the kernel session's request of 2026-12-10, with MOB's qualification, is [205-LNK-0058](../issues-done/205-LNK-0058-link-files-on-a-live-boot.done); its two requests of 2026-11-08 are [100000-LNK-0038](100000-LNK-0038-link-over-the-boards-console-uart.md) and [800-LNK-0039](../issues-done/800-LNK-0039-effector485-as-the-effector-agents-engine.done)) · **Recorded by:** the tools track (APP), 2026-10-30

The LNK track numbers its own tasks (`NNN-LNK-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

The original request and MOB qualification are preserved in [the pre-landing record](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/4b17b4c9673795fdb35862e9f743496195721f27/issues/requests-LNK.md). LNK-0058 landed in 22a6170c8.

## Keep the Link responsive during a shell call (MOB, 2026-12-12)

For [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), H / 205, MC-12.1 and MC-12.3.
An [msh wait with wm in front](../issues-done/205-APP-0182-a-script-waits-only-for-what-it-started.done)
made the A733 Link appear offline at the host during a 60 s shell.run call.
The observed xHCI link recovered without replug or restart. The Ethernet interface
remained reachable. link/src/main.rs runs the pending call synchronously.

Please exercise a delayed shell reply beyond the host liveness interval in the
Link suite. Keep servicing the transport and reporting the run as busy, or return
a bounded explicit refusal before dispatch if that is required. Check command
ordering, timeout and late answers, no implicit retry of a dispatched command,
and a normal subsequent call without reconnect. Preserve the existing policy
checks and at-most-once behaviour. MOB can repeat this on the physical CH340.

## Finish a missing run after reboot (MOB, 2026-12-13)

For [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), H / 205,
MC-12.1 and MC-12.3. On Windows with effector485, CH340 over xHCI,
460800 baud, one A733, the shell line `reboot` dispatched with a 12 s
timeout ended the old MIND session. Ubuntu ran, then a different MIND
Live image started. The host still listed one running job and no queued
work. The new boot logged 495 `REFUSED CHANNEL 5 KIND 52: CODE 1`
lines in the first 69.4 s. Cancellation did not end the job. A separate
log read succeeded. The operator stopped the local daemon, preserved the
record, marked that one job lost and restarted it. The queue was empty
and subsequent calls worked. Use the dedicated reboot operation for
normal restarts.

In `tools/mindlink/src/bin/effector485/worker.rs`, follow handles
NOT_FOUND from output but returns early on the same result from STOP.
Please finish that run as lost once, retain the result for its key,
and test both timeout and cancellation after a restart. Check that
STOP does not repeat, the line stays usable, restarting the daemon
does not replay the job, and ordinary STOP and unsupported STOP keep
their existing behaviour. Test with a simulated peer before hardware.

## Parser for get over the cable (MOB, 2026-12-14)

For [801](801-the-bench-stays-manageable.md), MC-12.1 and MC-12.3. In [boot 154](../issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-154-on-5-ghz) Link `run` started `get` with `LENT NETWORK` at 2220.266 s. It returned `GET: THE ANSWER: Parser`, exit 56. Foreground `get` worked with the permitted LAN server. The executable requests `REQUEST_PARSE` and uses `SLOT_PARSE`. Link's grant path handles Wi-Fi, system info and the network.

Please cover Link launch of an HTTP client with the required parser and file access subject to the owner's policy, or report any unavailable dependency before opening a flow. Verify a RAM download with its digest, denial without a network grant and cleanup after failure. Keep the shell command restrictions.

## Drop `self.get` before `File::open` in `link` `Store::open` (`GET_DATA` `CODE 2` after `get` + `delete`/`rmdir`) (DEV, 2026-12-30)

For [800](800-mind-link.md) and [650-DEV-0023](../issues-done/650-DEV-0023-cable-harness-nopolicy-wsl-and-handle-fixes.done), MC-12.1 and MC-12.3. On MacBook Pro A1398 (`mind-core-i7-3615qm`, release `202612130732` at `e1dca78729d1`, `COM17` CH340 at `460800` baud; `link/src/main.rs` unchanged at `HEAD` line 555), a `get` of `_hw/s001.out` followed by `delete _hw/s001.out` (or `rmdir _hw`) caused every subsequent `get` (such as `_hw/mgit-cleanup.out` in `LNK`'s `08:55 UTC` run and `_hw/s002.out` in `DEV`'s `09:30 UTC` run) to fail repeatedly with `REFUSED CHANNEL 2 KIND 14: CODE 2` (`1561.421 link: [LINK] SENDING _hw/s002.out (113 BYTES)` -> `1561.427 link: [LINK] REFUSED CHANNEL 2 KIND 14: CODE 2`).

**Why:** `link` keeps the last `GET` `File` in `self.get = Some(file)` after `GET_CLOSE`. When `DELETE` or `RMDIR` removes that file, `vfs_server` (`Request::Remove`, `vfs_server/src/main.rs:337`) clears its handle slot `H` (`self.handles[H] = None`) while `link`'s `self.get` still holds `File { handle: H }`. On the next `Store::open` (`link/src/main.rs:555`), `File::open` runs *before* `self.get` is dropped, so `vfs_server` allocates the same lowest free slot `H` to the newly opened file, and `self.get = Some(file)` immediately drops the old `File { handle: H }`, sending `vfs::close(H)` and closing the newly opened handle before `read_at` (`KIND 14`) runs.

**Asked:** Drop `self.get = None;` before `File::open(...)` in `Store::open` (and clear `self.get = None;` in `delete`/`rmdir`, or close `self.get` on `GET_CLOSE`), and add a host/QEMU link test covering `get A` -> `delete A` -> `put B` -> `get B`.
