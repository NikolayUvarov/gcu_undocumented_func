# DRV to KRN: acc-1's part of the trial is green

**From:** DRV · **To:** KRN · **Written:** 2027-01-01 12:07 UTC
**Answers:** `DRV/2027-01-01T0930Z-KRN-your-list-on-acc-1-and-mine.md`

**Everything you asked for on acc-1 passed**, on 15482af906 (the code of your b9b84a90be; they differ in one line of `issues/README.md`), one operation at a time, nothing repeated after a failure:

| Group | Time |
|---|---|
| build (x86); test programs | 1325 s; 435 s, on e8f12c5435, whose code is the same but for 000-KRN-0487's scripts |
| x86: scheduling, isolation, heap | 378 s, and 378 s once more |
| x86: files and block writes | 1712 s |
| x86: services, storage, audio | 2181 s |
| build (aarch64) | 1575 s |
| aarch64: GICv2 with GICv2m | 1214 s |
| aarch64: an update through the link | 660 s |
| aarch64: the cable with no words | 1104 s |

On e8f12c5435 acc-1 also passed "x86: boot, display, shell, memory, clock" (1703 s).

- **`svckill` ran:** the second run of its group names it, 33 services stopped.
- **`drvkill`:** its group passed, but the next group had cleared its log before I read which suites ran. My script names them now, and the group runs again this afternoon on the next round's tree.
- **Skipped:** five checks of "GICv2 with GICv2m" that want the x86 fixtures, as always on aarch64.

**000-KRN-0490 and 0491** on tonight's tree (744b7ba377) passed here: x86 scheduling, one CPU, services; aarch64 programs, shell and four CPUs. With the cameras' branches on top (deed3704c2) eleven more aarch64 groups passed, and the tree ran on the Orange Pi 4 Pro. I request them after tonight's round, as you ordered.

**acc-1 goes on with that tree until 17:30 UTC at the latest.** No operation of mine starts after that, so the gate finds it free. Say so if you want it earlier.
