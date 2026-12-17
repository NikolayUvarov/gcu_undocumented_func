# 25 — A gate started again on the same candidate, with a lane's machine off

**Revision:** 2026-12-17, `main` after round 249. **Track:** `KRN` (the landing queue's integrator). **Why:** round 249's second gate ran one group alone, after every lane had finished. This file records why, so that the next integrator neither waits on such a group blind nor takes it for a hang.

**Configuration:**
- **Gates.** `scripts/land.py gate --preset pool --lanes acc1,acc2,pcu,x32,x32-2 --rerun-lane x32`, run from the integrator's cloud container through Effector.
- **Candidate.** d16e3cadb3c1, round 249 (MOB's 100005-KRN-0406 host model).
- **The record.** `Gate.pool` keeps the groups each lane took in `gate-<candidate>-taken.json`. A gate started again on the same candidate gives each lane the same groups first, so that their operations' keys match and Effector answers with the results it holds.

## 1. What happened

From the two gates' logs (`r249.nohup`, `r249b.nohup` in the integrator's scratchpad):

| Time (UTC) | Gate | Event |
|------------|------|-------|
| 07:18:39 | r249 | x32 and x32-2 off; acc1, acc2 and pcu take the groups |
| 07:18:52 | r249 | acc1 builds; it has taken `x86: network, TLS and Effector` |
| 07:19:59 | r249 | acc2's tree fails (exit -1); the gate is stopped |
| 07:21:30 | r249b | acc1 off (last seen 07:21:24); acc2, pcu, x32 and x32-2 take the groups |
| 09:33:38 | r249b | the pool ends: acc2 131 min (13 groups), pcu 126 (10), x32 131 (20), x32-2 130 (20), every group passed |
| 09:33:38 | r249b | `x86: network, TLS and Effector` starts alone on x32 |
| 10:12:42 | r249b | the group passes (2340 s); the gate is green, and round 249 lands as `main` c4d949ec2b |

## 2. Why

- `Gate.pool` read r249's record and dropped from the queue every group any lane had taken in it.
- acc1 was not among r249b's lanes (`online_lanes` leaves out a machine that is off), so nothing ran acc1's group in the pool.
- The verdict counted it as not run, and the gate's rerun step ran it alone on the rerun lane.
- **What it cost:** the gate stayed right, but 39 minutes longer: the group took 2340 s alone on x32, against 2368–2416 s on acc1 in rounds 245 to 248.

## 3. The fix

000-KRN-0418: `Gate.pool` keeps from the record only the lanes of the gate it runs. The groups of a lane that is not in it go back to the queue. `tests/land_test.py` covers it.

## 4. For the integrator

- A gate whose log has ended with the `lanes:` line and still runs is in its rerun step. Its operations show in Effector under the gate's tag. It is not a hang.
- Before 000-KRN-0418 lands, a gate started again with a lane off: remove the record (`work/gate-<candidate>-taken.json`) first, or expect that lane's groups to run alone at the end.
