# 205-KRN-0414 — An ended program's last output kept among the last four, so another's exit does not take it

**Type:** kernel · **Owner:** `KRN` · **Priority:** P1 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-6.1, MC-12.3

## Problem

Round 245's gate (r245c, candidate 201084bd4436) failed APP's `faces_check` ([205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md)) three times in four runs, on x86 and aarch64, on x32 and x32-2.
- **What was seen.** The shell ran `faces --view both --auto 8` in front. Its output stopped after `[FACES] THE TEXT FACE SHOWS STATE 2`, and the prompt came back without the owner's last line, `[FACES] ENDED AFTER 8 S …`. `logs <owner>` answered `NO SUCH PID`.
- **Why.** The kernel kept the unread console output of one ended program only (`exited_console`).
  - A program in front, or a console program (no screen), leaves its unread lines there when it ends. Its launcher drains them after the exit (`CONSOLE_READ`, `TASK_LOGS`).
  - faces' owner is a console program, and so are its two faces. `FOCUS` takes only a task with a screen, so none of them is ever the kernel's task in front: all three are of one kind.
  - The faces end a moment after their owner, since their calls to it fail at once. Each exit replaced the owner's unread line. When either came before the shell drained it, the line was gone.
- **The same with two programs of the shell's.** A program run in the background (`run uptime &`) that ended was readable with `logs <pid>` only until another program ended with output, `uptime` in front for one.
- **Reproduced** in x86 QEMU (TCG, 4 CPUs, 5 busy host threads on 4 host CPUs): `faces --view both 1`, 40 times in one boot, lost the owner's last line 12 times. Two places, one for the program in front and one for console programs, still lost it 12 times in 40, since all three programs are console programs.

## Plan

The kernel keeps the unread output of the last `EXITED_KEPT` (4) programs that ended with some (`exited`, by PID, oldest dropped first).
- `CONSOLE_READ` and `TASK_LOGS` find it by PID, as before for one.
- A program that ends with nothing unread takes no place.
- The places are reserved at boot: four queues of 4 KiB.
- No ABI change: the calls answer as before, for more PIDs.

## Acceptance criteria

- The services suite: a background `uptime` that ended stays readable with `logs` after an `uptime` in front ended too (x86, 4 CPUs and 1 CPU).
- APP's faces, with this change merged, keeps the owner's last line under the same load where it lost it: `faces --view both 1`, 40 times, 0 lost.
- The kernel stays within its size budget.

## Progress (2026-12-17)

Made in ccfad6c5b0, on `main` 633bcf10b7. Local runs, x86 QEMU (TCG) in the container:
- **The services suite** on 4 CPUs passed, and the one-CPU group (`--cpus 1 --suites smp,isolation,heap,services`) passed. The new check, run against the kernel without this change, failed as expected: `logs 44` answered `NO SUCH PID`.
- **faces.** On round 245's candidate (201084bd4436, with APP's branch), with five busy host threads on four host CPUs: `faces --view both 1`, 40 times in one boot, lost the owner's last line 12 times without the change, and 0 times with it. A scratch loop in the test tree did this; it is not committed.
- **The kernel's size**, 8946 lines, is within its budget.

Left: the gate's run in its round, and APP's `faces_check` there once APP's branch carries this change.

## Related

[205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md); issue 074 (an exited console program's output); `LANDING/2026-12-16T2345Z-KRN-returned-app-faces-last-line-and-camera-drift.md` on `internal-dev-messages`.
