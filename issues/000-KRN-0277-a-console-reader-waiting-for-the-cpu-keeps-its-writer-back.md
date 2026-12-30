# 000-KRN-0277 — A console reader that waits for the CPU still holds its writer back

**Type:** kernel (console) · **Owner:** `KRN` (the kernel session), for DRV's report · **Priority:** P2 · **Status:** in progress (reopened 2026-12-30; done 2026-11-25 before) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-5.1, MC-12.2

## Problem

DRV saw the `vfs` suite's photo-pause check fail once in six runs (`KRN/2026-11-22T1850Z-DRV-the-vfs-suites-photo-pause-check-failed-once-dmesg-s-init-returned-only-its-last-4-kib.md` on `internal-dev-messages`):
- **The setup:** LEG9, QEMU with 4 CPUs, commit 89cf8a099, with another agent's host suite on the same PC.
- **What came back:** `dmesg -s init` returned 4322 bytes, cut in the middle of a line. The awaited line was before the cut.
- **The rerun:** the same tree passed seven minutes later.

The shape fits the console's 4 KiB queue, as 000-KRN-0030 left it. `LOG` holds a writer back only while the console's reader drained it within the last second. After that, the queue takes everything and drops its oldest bytes.

On a loaded host, the shell's virtual CPU can go without the host's CPU for more than a second. In that time `dmesg` writes on another CPU, the second passes, and the head of its output is lost.

The cause is inferred from that shape. It has not been reproduced.

## Plan

`CONSOLE_READ` records who read the console, and how much CPU time that reader had used by then.

`LOG` also holds the writer back while that reader:
- is ready (running, or waiting for a CPU);
- has used less than `CONSOLE_READER_NS` (1 s) of CPU since that read.

Such a reader is slow, not gone. 000-KRN-0030's bound still holds for one that went away: after a second without reads, a reader that exited, waits for something else, or runs without reading releases the writer.

## Acceptance criteria

- [x] Builds for x86 and aarch64.
- [x] The `services` suite's 12 KiB `cat` and its `dmesg` check pass, on 4 CPUs and on 1 CPU (QEMU x86, locally, 2026-11-23).
- [x] The `shell` suite passes: background programs still print (QEMU x86, 4 CPUs, locally (2026-11-23), on a tree of main 96d9b7ae00 with 000-KRN-0276, 0277, 213-KRN-0278, 801-NET-0093 and 0094).
- [x] The `vfs` suite passes (the same run). The failure DRV saw once in six was not reproduced: this says the change breaks nothing, not that it mends the failure.
- [x] `docs/api` describes the `LOG` row as it now is.

## Resolution

Landed in round 175 (main df11c5236d, LANDING/2026-11-23T0838Z-KRN-landed-df11c523.md), with the kernel budget raised to 8100 in a commit of its own (MC-1.2).
- `CONSOLE_READ` records its reader and that reader's CPU time (`kernel/src/scheduler.rs`). `LOG` holds the writer back while that reader is ready and has had under a second of CPU since its read. `docs/api`'s `LOG` row says so.
- Tested: `services` on 4 CPUs and 1 CPU, `shell` and `vfs` in QEMU x86 (locally), then round 175's gate (61 runs, no failure).
- The cause is inferred from the failure's shape. DRV's one failure in six was not reproduced, so this shows the change breaks nothing, not that it mends that failure. If the check fails again the same way, this task is reopened.

## Reopened — 2026-12-30

LNK saw the head of `dmesg -s init` lost again: LEG9 under WSL2, 4 CPUs under TCG, a load average of about 50. This time it is reproduced.

**How it is reproduced.** The new check `held_cpu_check` stops QEMU's thread of one virtual CPU for 1.2 s, three times, through `ptrace`, as an overloaded host does it. The other CPUs and the guest's clock run on. Meanwhile `memtest print 1500` prints 60 KB. In this container (QEMU 8.2.2, x86-64 under TCG, 4 CPUs):

| Kernel | CPU 0 held | CPU 1 | CPU 2 | CPU 3 |
|---|---|---|---|---|
| `main` (69dccc8e11), 2 runs of each | 0 lost | 0 lost | 1166 and 1401 of 1500 | 1401 and 1401 |
| this branch, 3 runs of each | 0 | 0 | 0 | 0 |

**The cause.** The console's writer is released a second after the last read, by the clock. 0277's first change kept it back longer for a reader that is ready and has had no CPU. It does not cover a reader that waits for something on the held CPU: a reply of a service that runs there. Such a reader is not ready, the second passes by the clock, and the queue drops everything but its last 4 KiB.

**The change.** The second is no longer counted by the clock. It is counted in the boot CPU's ticks (10 ms each) at which no CPU was behind. A CPU is behind when it runs a task or was woken for one, and took none of more than three ticks in a row. While the host holds a CPU back, the time does not count. A reader that is gone still releases the writer after a second of the machine's undisturbed running. On an overloaded host that second takes longer, once for each time the console was read.

What was tried first and was not enough:
- counting the boot CPU's ticks alone: still 1401 lost with CPU 2 held;
- taking only a CPU that runs a task as behind: still 1401 lost with CPU 3 held, which had been idle and was woken for a task it could not start.

**Left:**
- [x] `held_cpu_check` fails on `main`'s kernel and passes with the change (x86-64, 4 CPUs).
- [ ] The `services`, `shell` and `vfs` suites pass on x86-64 with 4 CPUs, `services` on 1 CPU, and the aarch64 groups with the console.

## Related

000-KRN-0030 (console back-pressure), DRV's 000-DRV-0094 request, where the failure was named.
