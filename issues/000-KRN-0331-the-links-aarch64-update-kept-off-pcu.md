# 000-KRN-0331 — The aarch64 groups that put through the link kept off PCU in the gate's pool, as they outran their limit there

**Type:** landing gate (`scripts/land.py`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-03: made on its branch; why PCU slowed is not found) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.1, MC-12.2, MC-12.9

## Problem

"aarch64: an update through the link" ran past its 3300 s limit on PCU in rounds 204 and 205. Each time it passed when it ran again alone on x32, in 1768 s.

"aarch64: the cable with no words", which puts a release through the same link, ran past it on PCU in round 206, with 28.2 of 32.5 MB put. It took 1803 s there in round 200. In round 206 the update ran on x32-128 and passed in 1788 s.

- **How far it got.** The runs' images, left on PCU, held 124 and 125 of 131 files, 29.2 and 29.5 MB of 32.5 MB. The put through the link was going on, at about 9.5 KB/s.
- **Before.** On PCU the put took 1000 to 1300 s from late October to mid-November, then 1500 to 1800 s to the end of November, and 1876 s in round 202 (17 KB/s). The group then took 2048 s of its 3300.
- **On x32-128** the same put took 1515 to 1635 s from round 182 to round 204, with no step at round 204.
- **Not other work on PCU.** Effector's list holds only this track's gate operations on PCU on 2026-12-03, one at a time. PCU had free memory, no swap in use, and ran at 2.8 GHz at 51 °C under a gate's group.

## What was measured, and what it rules out

On this session's container, 4 CPUs, QEMU 8.2.2 as on PCU; `MIND_PUT_BYTES` made the suite stop after about 1.4 MB, a change of the local copy that is not committed.

| Tree | Host CPUs | Put |
|---|---|---|
| `main` b0ec3e378 (round 204's code) | 4 | 1393040 bytes in 67.9 s (20.5 KB/s); 2625736 in 126.9 s |
| `main` b0ec3e378 | 1 (`taskset -c 0`) | 1393040 bytes in 232.7 s |
| `main` with 100004-KRN-0327's TLB part undone (`TLBI VMALLE1IS` on every map and unmap) | 1 | 1393040 bytes in 248.5 s |
| round 202's `main` 0a15309711ae | 1 | 1348208 bytes in 243.5 s |

- **On a starved host, round 204's code puts no slower than round 202's.** So the step on PCU is not shown to come from round 204's changes. One run each: tests are not proofs (MC-12.2), and this container is not PCU (MC-12.9).
- **100004-KRN-0327's TLB change is not the cause here.** Undone, the put was no faster. It was suspected because it broadcasts a `TLBI VAAE1IS` per page where a whole flush was one. In QEMU each broadcast stops the other CPUs.
- **While the put runs**, QEMU's CPU threads were 10 to 30 % busy each on 4 host CPUs: no CPU spins.

## Plan

1. **Keep both groups off PCU** in the pool: `KEPT_OFF` in `scripts/land.py`, as x32 and i9 keep off the groups that failed there (000-KRN-0227, 000-KRN-0296). They run on the other aarch64 lanes.
2. **Say so** where the pool's lanes are described (`docs/effector.md`).
3. **Find why PCU slowed**, when PCU is free of gates: the group alone there from a tree already built, and the probe on round 202's tree and on `main`'s.

## Acceptance criteria

- [x] `tests/land_test.py`: PCU takes another aarch64 group before either, and x32 still takes them. The check fails without the change.
- [ ] A gate of the change passes, with the groups on other lanes.
- [ ] Why PCU's put slowed is found, or this says what was ruled out there.

## Related

- 000-KRN-0227 and 000-KRN-0296: groups kept off x32-128 and i9.
- 100004-KRN-0327: its TLB change was the first suspect.
- `docs/effector.md`, section 4: the pool.
