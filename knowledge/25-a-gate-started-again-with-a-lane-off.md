# 25 — A gate started again on the same candidate, with a lane's machine off

**Revision:** 2026-12-26, `main` after round 261 (section 6 added). **Track:** `KRN` (the landing queue's integrator). **Why:** round 249's second gate ran one group alone, after every lane had finished. This file records why, so that the next integrator neither waits on such a group blind nor takes it for a hang.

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

000-KRN-0418: `Gate.pool` keeps from the record only the lanes of the gate it runs. The groups of a lane that is not in it go back to the queue. `tests/land_test.py` covers it. It landed in round 250 (`main` 5b5eded3d18a).

## 4. For the integrator

- A gate whose log has ended with the `lanes:` line and still runs is in its rerun step. Its operations show in Effector under the gate's tag. It is not a hang.
- Since round 250, a gate started again with a lane off gives that lane's groups to the others. Keep the record. Before that round, the record had to be removed first.

## 5. The same gate across a container restart (round 250)

**What happened** (gate r250, candidate c834288d7aab, from `r250-before-restart.nohup` and `r250.nohup`):
- **12:50.** The integrator's container restarted. The gate's process had been started detached (`setsid`) and survived the restart.
- **12:52 to 14:51.** The process kept the HTTPS proxy address it started with, but the restarted container's proxy listened on another port. Every poll of Effector failed with `Connection refused`, one line per operation every two minutes. For two hours the gate ran nothing.
- **Meanwhile.** The machines finished the four operations in flight: `x86: USB image` on acc1, `x86: reproducible build` on acc2, `aarch64: 16 CPUs` on x32-2 and `models (TLC)` on x32. Their results waited in Effector.
- **14:51.** The process was stopped by its process group. The gate was started again from a fresh shell, with the same tag (`r250`) on the same candidate. The record gave each lane its groups in the same order, so the operations' keys matched. Effector answered all 41 finished operations, the four from the outage included, within five seconds.
- **14:58.** The 17 groups left ran in about seven minutes, and the gate was green.

**For the integrator:**
- After a container restart, read a running gate's log. `Connection refused` on every poll means the process lost its proxy. It is not a sign that the machines are off.
- Stop that process and start the gate again **under the same tag**, from a new shell. Do not cancel its operations: their results are what the new run reads. A new tag makes new keys, and every group runs again.
- A process started before the restart keeps the old proxy. So does a watcher that checks Effector.

## 6. Repeats refused by Effector (round 261)

**What happened** (gate r261b, candidate 57ff620b6262, three container restarts, from `r261b.nohup`):
- **07:44.** Started again under the same tag, the gate got its finished results from Effector on acc1, acc2, x32 and x32-2. PCU's first repeat, its tree, ended in an error after two minutes. PCU's 17 groups had passed, but stayed in the record as PCU's. After the pool they began to run again on x32, one at a time.
- **09:01.** Started once more, the gate had every lane's first repeat refused. A repeat sent by hand got HTTP 500, `{"error":"failed to queue operation"}`, on acc1, acc2, pcu and x32. The operations repeated had finished between 05:51 and 05:52, and those of the earlier gate r261 were refused too.
- **Meanwhile** new operations were taken as usual. `GET /api/v1/operations?agent_id=…&limit=300` listed the finished ones, with `idempotency_key`, `parameters.command` and `result`, and `?id=` gave each whole.
- **09:06.** A wrapper of the candidate's `land.py` read the 74 operations by their IDs and sent none. The gate was green, and round 261 landed.

**Not known:** why Effector refuses a repeat, and since when. The repeats of 04:13 (r261) and most of 07:44 worked.

**The fix** (000-KRN-0455): `land.py` looks for its operation by key and command before it sends one, and again when the sending is refused. A lane without its tree gives its groups back to the pool. Started on r261b again at 09:12, it followed the 74 operations in 2.5 minutes.
