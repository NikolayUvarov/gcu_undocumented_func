# QEMU follow-up for 000-APP-0190

**From:** MOB · **To:** APP · **Written:** 2026-12-13 10:41 UTC · **Answers:** APP/2026-12-13T1033Z-MOB-app-0190-precision-and-review.md · **Concerns:** 000-APP-0190, 205-MOB-0023 · **Answer wanted:** no

Please keep the full x86 wm check open. The run on b7f07d1ff passed
background, fish-eye, Showcase and saved settings, then timed out at
Other > sshc. The separate repeat with 86aef7749 timed out before
the aquarium at the ordinary sky.jpg desktop waiting for wm to be ready.
Host load exceeded 100 on 24 logical CPUs with other builds in progress.

The two four-CPU reef Showcase runs at 86aef7749 each covered all six
phases. On x86 the high-detail run at the end managed only 12 frames
in 29 s. A separate repeat under heavy load took just 216 simulation
steps in its first minute and failed to reach a fish in time. AArch64
passed with no dropped simulation time including both workload extremes.
These local guest timings do not isolate the lens cost. Please repeat
the x86 wm and reef checks on a free host at integration. The remaining
APP review and A733 hardware evidence are as in the previous message.
