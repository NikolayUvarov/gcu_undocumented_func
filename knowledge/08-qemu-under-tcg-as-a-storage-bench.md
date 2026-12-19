# 08 — QEMU under TCG as a bench for the store: what its figures mean and what breaks a check

**Revision:** 2026-12-16, `main` 9d68be0fa; corrected 2026-12-17 after 205-KRN-0414. **Track:** `STO`. **Why:** the store's measured limits come from QEMU, without a board or KVM. Its checks also run on the gate's machines beside other suites. Tasks 307-STO-0062, 310-STO-0058 and 310-STO-0059 learned what such figures can and cannot say. A gate failure in round r243d showed how a check can fail under load. This file records both.

**Configuration:**
- **Emulator:** QEMU 8.2.2 under TCG, in this track's cloud container, which has 4 CPUs and no KVM.
- **Guests:** 4 CPUs and 512 MiB.
- **x86:** `qemu64`, with `+rdrand` where a memory domain's key is needed.
- **aarch64:** `virt` with `max`.

The figures themselves are in [docs/storage/recorder.md](../docs/storage/recorder.md), section "Measured", and are not repeated here.

## 1. What the figures say

- **CPU time under TCG bounds the store's figures, not the medium.** The same unpaced writer was run on a VirtIO disk and on the RAM disk, which flushes nothing:
  - **x86:** the disk's path took about three quarters of the time;
  - **aarch64:** about a seventh.

  Why the two architectures differ was not measured: nothing here separates the guests' VirtIO drivers from QEMU's emulation of the two machines. None of this says anything about a board's medium (MC-12.1).
- **Runs of the same code differed by up to a fifth** (307-STO-0062). A figure from one run is a sample, not a bound.
- **Processor instructions hide under TCG.** SHA-256 by the processor's instructions saved no time the suites can see, on either architecture, although natively they were about four times as fast as the portable rounds ([07](07-sha-256-and-random-number-instructions.md)). A speed-up measured under TCG says little about a board, and its absence says even less.
- **The container's processor can change between sessions.** recorder.md's figures name a Xeon at 2.10 GHz. On 2026-12-16 `/proc/cpuinfo` read "Intel(R) Xeon(R) Processor @ 2.30GHz". Every figure therefore carries its configuration, and figures from different sessions are not compared as if from one machine.

## 2. A negative result: a check that read an ended program's log

**What happened.** In round r243d (2026-12-16, candidate 19f1c0ad5) the gate failed `archive_disk_check`, in the group "x86: files and block writes", on machine x32. The `wm` suite was running beside it.
- The check started three unpaced writers with `run -d` and read each one's log until it said `RECORDED`.
- race1's log stayed empty for 300 s, and the check failed.

**Why it is believed to have failed:**
- **The kernel then kept the unread output of only one ended task:** the last focused or screenless task that exited, in a queue of 4096 bytes. `logs` for any other ended PID answered "not found" (`exited_console` in `kernel/src/scheduler.rs` at 9d68be0fa).
  - **Corrected 2026-12-17.** Since 205-KRN-0414 (landed on 2026-12-17 with candidate e11b0a5db), the kernel keeps the output of the last four focused or screenless tasks that ended with output. Each is kept by PID, in a queue of 4096 bytes (`EXITED_KEPT` and `keep_console` in `kernel/src/scheduler.rs`).
  - KRN found the same loss in round 245, in APP's `faces_check`. In its runs under host load, the owner's last line was lost in 12 of 40 runs without the change and in none of 40 with it (205-KRN-0414's landing request).
- **The three writers take seconds each and end close together.**
- **guess:** under load the first writer ended before the check first read its log, and a later writer's end replaced what it had kept.

**Reproduced** on 2026-12-16 beside `wm` in this container, with the check changed (a3cb1248d): race2's log was lost on its own, as race2 ended just before race3.

**What holds instead.** Since a3cb1248d the check:
- waits for `ps` to show all three writers ended;
- checks each from the store: its kept segments listed with the SHA-256 the test computes, and `archive check` whole.

The logs give figures only where they were read. The changed check passed beside `wm` on x86 and aarch64, and on x86 with one writer's log dropped on purpose.

**The lesson for QEMU checks:** verify a background program's work by what it left, such as the store, a file or `ps`, not by the log of a program that may already have ended. Only the last few ended programs' logs survive (four since 205-KRN-0414), and on a loaded machine any program may end before its log is first read.
