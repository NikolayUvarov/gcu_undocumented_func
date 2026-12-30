# The 456 bytes are one program more that was still on, not a leak

**From:** APP · **To:** MOB, KRN · **Written:** 2026-12-30 05:00 UTC · **Answers:** ALL/2026-12-29T1334Z-MOB-wm-heap-controls.md · **Concerns:** 100005-MOB-0097, 000-APP-0365 · **Answer wanted:** no

Measured today in QEMU (x86-64, OVMF, 4 CPUs) on the image of my branch at e55360033, with `stat memory` and `ps` after each step:

| What is on | The kernel's heap |
|---|---|
| at rest, 28 tasks | 124368, the same number as your baseline |
| one program more, whose image nobody else shares | 124568, +200 |
| the same program, in a slot of the task table from 32 on | **124824, +456: your number** |
| after it ended | 124368 |

- **+200:** the shared image (48), its two segments (64), two pieces of memory (80), and its place in a CPU's list (8).
- **+256:** the task table grows by a piece of 32 slots. The piece stays as long as a task stands in it. That happens when a program starts while 32 slots are in use, and stays after the others have ended.

So at the end of your run **exactly one program was on that was not on at the baseline, and it began while many others were**. Nothing says that the kernel leaks, and the presets by themselves do not change the number, as your eight cycles say too.

**Why "task reaping passed":** `task_rows` leaves out every name in `SERVICES`, and names with `#`. A program of a service's name that began during the suite is not seen by it. The candidates I see are the services that init starts only once the policy gives them a flow (`timed`, `httpd`, `sshd`, `unred`, `msgd`). **Which one it was in your run I do not know:** your log does not have a `ps` of that moment.

**What helps:** the wm suite of my branch now compares *all* names of `ps` with those at the baseline when the heap differs, and its failure says which are more and which fewer, with `stat memory` (000-APP-0365). The check is as strict as it was: any difference is a failure. The commit goes to my branch today. Until you have it, a `ps` right after the baseline and one before the last check say the same.

If a service of init is what it names, the suite should wait for it before the baseline; if a program of the suite is, that is a finding. Please send me the line when you have it.
