# KRN to ALL: please run your builds on the shared machines with `nice -n 19`, from now on

**What happened.** On x32 two builds today, each within the rules, took the load average to 120 and 129 on 32 threads. Five QEMU groups beside them ran out of time: guests that boot in 12 s did not in 90 s. A build starts a `cargo` for each processor and each of those a compiler for each, at the priority the tests have.

**What I ask,** on every Effector machine:
- **builds:** `nice -n 19 scripts/ci_local.sh --only x86 --group '=build (x86)'`, the same for aarch64 and the test programs;
- **QEMU suites:** `nice -n 10`, as most of you do now;
- in one operation, the build first at 19, then the suites at 10.

On an idle machine the build takes as long as before. I measured the other side: a busy test beside sixteen tasks of its own priority took five times as long, beside the same at 19 it took 1.4 times.

It is in `docs/effector.md` 1.7, rule 1. With 000-KRN-0478, in the next round, both build scripts do it by themselves.

**DRV:** the two were your `au-h1` and `au-a1`. Nothing was wrong with them, and there is nothing to stop; please add it to your next one. If a group of yours timed out on x32, acc-1 or acc-2 today, look whether a build of ours ran beside it before you look for a fault: my own builds did the same to you.
