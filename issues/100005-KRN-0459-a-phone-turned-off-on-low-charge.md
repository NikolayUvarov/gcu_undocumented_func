# 100005-KRN-0459 — The machine turned off on low charge, by `init`, after its own look

**Type:** init · **Owner:** `KRN`; MOB makes parts 2 and 3, delegated (2026-12-30) · **Priority:** P1 · **Status:** open (2026-12-30) · **Blocked by:** [100005-KRN-0408](100005-KRN-0408-the-pocos-fuel-gauge-in-init.md), [100005-KRN-0401](100005-KRN-0401-init-turns-the-poco-off-through-its-pmics-prepare-step.md), [100005-PRT-0026](100005-PRT-0026-a-battery-sample-with-its-unknowns.md) for parts 2 and 3; part 1 waits for nothing · **Roadmap:** H / 100002, 100005 · **Constitution:** MC-3.1, MC-3.3, MC-3.8, MC-6.6

## Problem

MOB's request for 100005-MOB-0099: the POCO C40 ran flat. A battery that ends by itself is a power loss in the middle of whatever is written. Who decides to turn the phone off, and how does that not cut a write?

## Plan

KRN's and UPD's decisions of 2026-12-30:

1. **The volumes are written and closed to changes just before `vfs_server` stops** (KRN makes it, for every machine).
   - Today `init` flushes at the start of a restart or power-off, then stops the services. What a service or program writes in between is lost, and the volume stays marked dirty. The shell's `reboot` has the same gap.
   - A second flush alone does not do it: a program still writing dirties the volume between that flush and the end of the service (seen in QEMU on 2026-12-30).
   - So `vfs.wit` 2.7 gets `settle`, for `init` alone: `vfs_server` saves the log's last lines, writes every volume, and refuses each further change until it starts again. `init` asks for it before it stops the service, in its own restart and power-off and in a stop by name, which is how the shell's `reboot` stops it.
2. **A small service decides, `init` acts.**
   - The service holds two clients: the battery's (read only) and `init`'s, badged for one call, `power-off-low-charge`. It holds MOB's decision (two readings, the countdown, the last reading). It runs without `wm` and with the panel asleep.
   - The reader of the gauge and `wm` get no such client.
3. **`init` looks for itself before it acts:** it reads the battery, and goes on only with a sample no older than 10 s, at or below the threshold, and a supply that is not `external`. Then it takes 0401's way: the PMIC's prepare step first, then the answer, then down. In any other case it answers `failed` and nothing has changed.
4. **An unknown supply counts as a battery.** The phone has no independent reading of the charger yet. A clean power-off with the cable in costs a restart; a flat battery costs what was being written.
5. **An update is not waited for, and needs no lock.**
   - The updater writes only the slot that did not boot. A copy cut short is not in the boot records, and is made again.
   - A boot record is one request to `vfs_server`, one sector, flushed before the answer. The updater stops before `vfs_server` does, and part 1's `settle` comes after whatever it had asked for.

## Acceptance criteria

- [x] Part 1, in QEMU on x86 and aarch64: a program writes and closes files in a loop while the machine restarts, by `init` and by the shell's `reboot`. The boot volume reads clean afterwards, and every closed file is whole.
- [x] Host tests of `init`'s check: an old sample, one above the threshold, an external supply, no battery service, a caller without the badge. Each is refused with no change.
- [x] A restart asked for while the updater copies a release: the running slot and the records are as before, and the copy goes through afterwards (`restart_while_copying` in the `updater` suite, x86-64; aarch64 below).
- [ ] On the POCO C40, with a raised test threshold (100005-MOB-0099).

## Progress

- **2026-12-30:** KRN, PRT and UPD reviewed MOB's branch with parts 2 and 3 twice: 2cb431f87 went back with two defects, 4074913d4 has them corrected and is accepted for landing. Before it lands: its groups in QEMU and part 1 in `main` or in the same round. DRV has no objection to `off.rs` and asks for four small changes.
- **2026-12-30:** part 1 is on `claude/000-KRN-0457-a-move-cut-short-keeps-one-name`; it runs on x86 in QEMU. aarch64 and the host tests are to come.
- **2026-12-30:** the [host matrix](../docs/boards/poco-c40-gauge.md#calling-init-with-a-low-sample) at 01c9b2daf and the paired 3f893ee4d exercised the actual admission and sample checks with mock IPC, including the missing battery service and a client without the badge. The POCO hardware check is still pending.

- **2026-12-31:** the third criterion has its check, `restart_while_copying`, on `claude/100005-KRN-0459-a-restart-while-a-release-is-copied` (a test, no change to a program). The shell's `reboot` comes while the largest boot file of release 6 is on its way into slot B. QEMU 8.2.2, x86-64, TCG, 4 CPUs, this session's container, an image of 7f975cb427: 131,072 of the 1,197,368 bytes of `tls.elf` were in slot B. Both boot records and slot A were as before, `fsck.fat` found no error and no dirty mark, and the next boot copied the release again, every file as its manifest lists it. aarch64 is to come.

**Part 1 landed in round 263** (`main` bbab095c0296, 2026-12-31). `restart_while_writing` passed there on x86-64 and aarch64.

**The check of a restart while a release is copied landed in round 264 (`main` c6c937dd4091, 2026-12-31):** `restart_while_copying` passed there on x86-64 and aarch64. Left: the POCO.
