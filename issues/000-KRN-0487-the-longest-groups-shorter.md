# 000-KRN-0487 — The gate's longest groups made shorter

**Type:** the landing queue · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** none · **Roadmap:** A / 000 · **Constitution:** MC-12.1

**Asked by:** the maintainer, 2026-12-31: can the longest group be split?

## Problem

A gate cannot end before its longest group does, and a group that failed runs again whole. Measured in 2026-12-30 and 31's gates and trials:

| Group | Seconds |
|---|---|
| x86: files and block writes | 3181 to 4485 |
| x86: network, TLS and Effector | 2977 to 3599 |
| aarch64: network, TLS and Effector | 2410 to 2429 |
| x86: services, storage, audio | 1995 to 2179 |
| x86: the updater and an update through the link | 1947 to 2139 |
| host tests | 1100 to 1948 |

What a group spends on each of its suites was not known: the logs had no times.

## What changes

1. **`tests/qemu_smoke.py` says how long each suite took** (`NOTE: suite vfs: 193 s`), so groups are cut by measured times.
2. **`host tests` is not split: its tests run four at once.** On x32-128 the group took 1100 s: 101 s compiling, 730 s of tests one after another, the longest `write_screen` with 111 s, `calc_files` 84 s and `rec` 70 s. Each test's output is kept and printed in name order, the first failure alone. The tests that measure time have lines of their own and still run alone.
3. **The two groups of the network and the one of the files are split** by the measured times, in `scripts/ci_local.sh` and CI together. `tests/gate_suites_test.py` holds that no suite is lost.

4. **A failed group runs again as soon as a machine is quiet,** not once every lane is. In round 264's gate "x86: services, storage, audio" failed on acc-1 at 20:37 UTC, and its run alone had to wait for groups of up to an hour on acc-2 and x32-128 while acc-1 stood idle. "Alone" means that nothing else runs on that machine. No other group starts until the failed one has run, as the maintainer decided on 2026-12-19; what runs elsewhere goes on to its end. A build still waits for the whole pool.

**The network, x86-64,** on `un-i9` alone, 2026-12-31, 9f02a02697, 3128 s in all: `net` 1331, `tls` 788, `effector` 849, `hub` 107, `hubupdate` 53. So "x86: network" is `net`, `hub` and `hubupdate` (1491 s), and "x86: TLS and Effector" the other two (1637 s). aarch64's is split the same way; its suites are not timed yet.

**The files, x86-64,** in the same run, 4099 s in all: `vfs` 254, `edit` 2527, `disk` 31, `block` 200, `store` 1019, `storefaults` 68. `edit` held the checks of four programs, those of `write` alone 34 of 55. It is three suites now: `edit` (the editor and `calc`), `write`, and `read` (`read`, `gallery` and `camera`'s window), in two groups of their own, "x86: the editor, tables and readers" and "x86: the documents of write". On `un-i9` alone (8158131ca6, 2026-12-31) `write` took 1386 s, `edit` 460 s and `read` 672 s. So the 4099 s are three groups of 1572, 1134 and 1387 s. All passed, `read` on its second run: the first stopped at a check that reads half a line of the log, which APP is told.

**The reproducible build** became the longest group once the others were split: 3307 s on acc-2 in round 264, as it is two clean builds one after the other. On x32-128 it took 748 s (0308d91da3, 2027-01-01, beside the other lane's suites), so acc-1, acc-2 and the slower machines leave it alone.

**The update from the previous release** builds `main` as it was before, in a tree of its own. That tree was named after its commit, so every commit to `main`, one of text too, had it built from nothing again: 3068 of the group's 3472 s on acc-2 (aa171671aa, 2027-01-01, beside other tracks' work, load 30). One tree for each architecture is moved on to the new commit now, and its build goes on from the last one. Tried on a stand-in repository: a first run, `main` moved, files changed by hand, a directory that is no worktree, a clone made anew. From nothing the group took 1415 s on acc-1 and 414 s on x32-128, both quiet (50786aadef and 16bc576146, 2027-01-01). What a build that goes on saves there is still to be measured.

## Acceptance criteria

- [x] The suites' times of the two x86-64 groups, measured on one machine (`un-i9`, 2026-12-31, above).
- [x] `host tests` passes the new way on x32-128, the only machine of the gate that runs it: 588 s, where round 264's gate took 1179 s (0308d91da3, a trial tree of the next round, 2027-01-01).
- [x] The split groups pass, and every suite is still run (`tests/gate_suites_test.py`). On trial trees, 2027-01-01: "x86: network" 1467 s and "x86: TLS and Effector" 1634 s on acc-1, "x86: files and block writes" 1449 s and "x86: the editor, tables and readers" 1003 s on x32-128 (0308d91da3); "aarch64: network" 1073 s (0308d91da3) and "aarch64: TLS and Effector" 1471 s (aa171671aa) on acc-2. "x86: the documents of write" 1215 s on x32-128 (4f4d9284d1).
- [ ] A gate with them, and its longest group.

## Related

[000-KRN-0405](../issues-done/000-KRN-0405-host-tests-in-two-gate-groups.done), [000-KRN-0483](000-KRN-0483-the-gate-by-each-machines-pace.md).
