# 19 — The gate's host tests group at its time limit, and a gate that went silent after a container restart

**Revision:** 2026-12-25, `main` 855ed7e3c; first written 2026-12-16 at 3c557d409. **Track:** `KRN` (the landing queue's integrator). **Why:** round 244 did not land, for two reasons that were not the candidate's code. First its gate went silent. Then its `host tests` group ran out of time with no test failing. Both are recorded so that the next integrator neither waits on a silent gate nor takes a group at its limit for a regression.

**Configuration:**
- **Gates.** `scripts/land.py gate --preset pool`, run from the integrator's cloud container through Effector.
- **Machines.** x32 and x32-2 are two lanes of one 32-core machine. The group limit is `GROUP_LIMIT`, 3300 s.
- **The group.** `host tests` is `scripts/host_tests.sh`. It compiles each `tests/*_host.rs` with `rustc --test`, one after another, and runs it.

## 1. The host tests group grew past its limit

Its time on its lane in each gate, from the gate logs:

| Gate | Date (UTC) | Lane | Result |
|------|------------|------|--------|
| r240 | 2026-12-15 07:05 | x32 | PASS, 2594 s |
| r241b | 2026-12-15 09:46 | x32-2 | PASS, 2465 s |
| r242 | 2026-12-15 12:28 | x32 | PASS, 2514 s |
| r243c | 2026-12-16 07:00 | x32 | PASS, 2937 s |
| r243d | 2026-12-16 08:53 | x32 | PASS, 3017 s |
| r243e | 2026-12-16 11:45 | x32 | PASS, 3032 s |
| r243f | 2026-12-16 13:31 | x32-2 | PASS, 3185 s |
| r244b | 2026-12-16 17:04 | x32 | FAIL at 3300 s |
| r244b, rerun alone | 2026-12-16 19:37 | x32 | FAIL at 3300 s |

- **No test failed** in either r244b run. The group was stopped at the limit while still running.
- **The time grew with the tests.** Each round adds host test files, and each costs a compile of its own. Over two days the group went from 2465 s to past 3300 s.
- **The rerun alone did not help.** So the cause was the group's own length, not a neighbour's load.

**The fix:** 000-KRN-0405, in round 245.
- `host_tests.sh --part files` and `--part crates` are two gate groups.
- The loop's test files compile side by side (`MIND_HOST_JOBS`, 8 by default) and still run one after another.
- Measured once on the integrator's container: the loop's 277 files compiled in 83 s with 4 jobs, and ran in 315 s. This was not measured on x32, so the gate's own time will show what the split gives there.

**It grew back** (2026-12-25, 000-KRN-0450). After the split "host tests" took 2778 s in r252, 2452 in r254, 2359 in r255, 2837 in r257c and 2542 in r258, then 3151 s on x32-2 for a branch with one more host test.
- **The cause was not the tests.** `tests/gate_test.py` makes each call of `host_tests.sh` fail in turn. With *n* calls that is *n*²/2 stand-in calls: 767 calls make about 294,000. They ran one after another, and x32's load was 1.3 on 32 processors.
- **The fix:** the runs go side by side on half the processors, each with a place of its own. The same group on the same lane took 618 s an hour later.
- **How to see it:** a group that is long while the machine's load is near 1 waits on work that is not spread. `ps` on the machine shows which test it is in.

**What to do next time.** When a group fails at exactly its limit with no failing test, look at its times in the last gates before rerunning it. A steady climb means the group needs splitting, not a rerun.

## 2. A gate that went silent after the container restarted

**r244**, candidate f2b35570a059:
- Its last line was at 15:37:15 UTC: acc2's "PASS 336s build (x86 test programs)".
- The integrator's container restarted at about 16:00. The gate's process, started with `setsid`, survived the restart.
- After that it printed nothing more. Its operations on the machines went on, but every poll of them failed, and `Effector.run` swallowed each failure, `SystemExit` included.
- **What was done.** At 16:09 the process was stopped, its operations on acc1, acc2 and x32 were cancelled by their IDs, and the gate was started again as r244b.
- **Not known.** Why each poll failed after the restart: the process said nothing, so the error was never seen. That is the finding.

**The fix:** 000-KRN-0402, in round 245. `Effector.run` prints each failed poll with its time, its operation and the error, and goes on following the operation. `land_test`'s `test_a_failed_poll_is_said_and_the_operation_followed` checks it.

**What to do next time.**
- After a container restart, check the gate's log for new lines within a few minutes.
- With 0402 in place, a gate that cannot poll says so. Without it, silence while operations run is the sign.
- Restart the gate rather than wait. Cancel the old operations by their IDs first, so they do not hold the machines.
