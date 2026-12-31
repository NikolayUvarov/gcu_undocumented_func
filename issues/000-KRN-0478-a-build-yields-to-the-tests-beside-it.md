# 000-KRN-0478 — A build yields the processor to the tests beside it

**Type:** build, gate · **Owner:** `KRN` · **Priority:** P2 · **Status:** ready, waits for a round (2026-12-31) · **Blocked by:** — · **Roadmap:** I / 000 · **Constitution:** MC-12.1

## Problem

Four groups failed on x32 on 2026-12-31 between 11:12 and 11:16 local time, on two trees of the next round (d40d665152bd and 5c60de87ad4f):

| Group | Where it stopped |
|---|---|
| x86: files and block writes | a boot that said nothing for 90 s after the kernel's first lines |
| x86: network, TLS and Effector | a boot that did not leave the bootloader in 90 s |
| aarch64: network, TLS and Effector | no prompt after `netcheck cards` |
| aarch64: tools | a boot that stopped among its services |

**The cause** was another track's build, begun there at 11:12:18 and ended by 11:18. It was within the rules. The load average was 120 to 128 on 32 processors. A build runs a `cargo` for each processor, and each of those a compiler for each as well, at the priority the tests have (`nice 10`). A test's guest has four processors of its own and limits in seconds.

**Again at 11:41.** The same track's next build took the load to 129. "x86: files and block writes", on its second run, and "aarch64: network, TLS and Effector" stopped at a wait within two minutes; each had passed for twenty minutes before.

**How much a boot slows down.** The boot that had failed was then repeated sixteen times on the same machine, d40d665152bd: 32.8, 48.5 and 34.1 s at a load of 107 to 120, 18.7 s at 107 to 93, and 11.8 to 13.0 s below 80. All sixteen passed.

The gate asks the tracks to run nothing heavy beside it, but a track's own runs have no such cover.

## What is made

Both build scripts lower themselves, and so all they start, to the lowest priority (`yield_to_others` in `scripts/build_jobs.sh`, `renice -n 19`). The tests stay at 10. On an idle machine a build is as fast as before.

It works between tracks: on x32 and acc-2 every operation runs in one scheduling group, Effector's service, so the priorities are compared across them.

## Acceptance criteria

- [x] A job of either script runs at 19, whatever the script's own priority was (`tests/build_jobs_test.py`).
- [x] Measured: four busy tasks at 10 alone took 2.0 s; beside 16 others at 10, 10.0 s; beside the same 16 at 19, 2.8 s (4 processors, this session's container, 2026-12-31).
- [ ] The four groups pass on x32 on the same trees with no build beside them.

## Related

[000-KRN-0020](../issues-done/000-KRN-0020-parallel-build.done) (builds in parallel), [000-KRN-0419](../issues-done/000-KRN-0419-the-gate-under-reservations-and-its-stop-at-a-confirmed-failure.done).

## Progress

**Landed in round 264 (`main` c6c937dd4091, 2026-12-31).** Left: the last criterion as it stands. The four groups were not run again on those two trees.
