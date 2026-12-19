# 000-KRN-0419 — The gate under reservations, PCU without aarch64 builds, and its stop at a confirmed failure

**Type:** tooling (`scripts/land.py`) · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-19) · **Blocked by:** — · **Roadmap:** the landing queue (AGENTS.md, section 4) · **Constitution:** MC-12.1, MC-12.2

## Problem

The maintainer's review of the gates (2026-12-19), from the records of rounds 221 to 250. A round costs 9 to 12 machine-hours and two to two and a half hours. Four things made gates longer than they need to be:

- **A limit of our own.** `GROUP_LIMIT` (3300 s) ended a group inside Effector's fixed 3500 s, and PCU's clean aarch64 build ran into it in r246 and r250 (`FAIL 3300s build (aarch64)`, an hour lost each time).
  - Effector has no such limit. Its 1–60-minute reservation is a renewable lease: a command sent under a reservation runs while the lease is renewed, plus `timeout_seconds` after the last one. Every gate agent reports `renewable_execution_timeout: true`.
  - The maintainer: the reserve is only a guard against forgotten reservations; two hours by default; nothing may fail by it.
- **PCU's aarch64 builds.** A clean build took from 1268 s up to more than 3300 s there. The maintainer: no aarch64 builds on PCU; its other builds stay.
- **A red gate ran to its end.** A failed group ran again alone only after every other group: 2 hours more for a red round (rounds 229, 234, 238, 244, 245).
- **The quick checks ran last.** The longest-first order put the NRL checks (52 s) and the models (201 s) at the end, though they fail rounds (round 229).

## Plan

1. **Reservations.** Each lane holds one queue's lease for its work (`POST`, `PATCH`, `DELETE /api/v1/terminal-reservations`):
   - 60 minutes, renewed every 20 minutes by a thread of the gate;
   - its operations carry the reservation's session and PIN, with `timeout_seconds` 3600: the default reserve of two hours;
   - the PIN in a 0600 file in `$LAND_WORK`, never printed, so that a gate started again renews it;
   - released when the lane has no more work. `GROUP_LIMIT` becomes a guard of three hours against a hung group.
2. **PCU** builds x86 only (`POOL_PARTS`), and takes the groups it ends within `SLOW_CAP` (1200 s) at its factor of 1.5, no 16-CPU guest.
3. **The stop at a confirmed failure.**
   - A failed group or build holds the pool: no group starts.
   - Once no operation runs, it runs again alone: a group on the rerun lane, a build on another lane.
   - A second failure ends the gate red at once. The rest is "not run".
4. **Quick checks first:** `FIRST` (network driver without legacy, NRL checks, models) before the longest.
5. **Tests:** `tests/land_test.py` for each.

## Acceptance criteria

- `tests/land_test.py` passes with the new cases:
  - the quick checks first;
  - PCU's x86 groups and its cap;
  - a group failed once, then passed alone, so the pool goes on;
  - a group failed twice, so the gate stops red, the rest not run and nothing beside the run alone;
  - a lane's reservation taken, renewed from the file and released, its PIN never printed.
- **On Effector:** a reserved operation shows `timeout_mode: reservation`, and its `execution_deadline` moves when the lease is renewed.
- **The first gate with it** runs its lanes under reservations, and PCU builds no aarch64 image, as seen in its log.

## Progress

**2026-12-19.** Made on `claude/000-KRN-0419-gate-reservations-and-a-stop-on-red`.
- `tests/land_test.py` passes (17 tests, 3 of them new).
- On Effector, PCU, a reserved operation of 40 s:
  - it ran with `timeout_mode: reservation`;
  - its `execution_deadline` moved from 15:33:00 to 15:33:12 UTC when the lease was renewed;
  - it ended `completed`;
  - the reservation list was empty after the release.
- The rules are in `AGENTS.md` section 4 and in `docs/effector.md` (rule 3, section 4) and its Russian version.

## Related

[000-KRN-0210](../issues-done/000-KRN-0210-the-updater-group-ran-past-its-limit-once.done) (the group's own limit), [000-KRN-0331](../issues-done/000-KRN-0331-the-links-aarch64-update-kept-off-pcu.done), [000-KRN-0397](000-KRN-0397-the-lanes-of-one-machine-build-before-their-suites.md), [000-KRN-0418](000-KRN-0418-a-gate-started-again-gives-back-an-off-lanes-groups.md).
