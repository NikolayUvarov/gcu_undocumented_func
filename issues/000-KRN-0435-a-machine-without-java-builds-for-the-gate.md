# 000-KRN-0435 — A machine without Java builds and tests for the gate

**Type:** tooling · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-23) · **Blocked by:** — · **Roadmap:** A / 000 · **Constitution:** MC-12.1

## Problem

- PCU takes no part in a landing round. Each gate since round 254 at the latest starts "build (x86)" there and gets `ERROR 0s`. The log on PCU says `Missing: java` (`r256b/pcu-01/land-group.out`).
- `scripts/ci_local.sh` asks for Java whenever a group of the host part is chosen. Only "models (TLC)" uses it, and "build (x86)" belongs to the same part. In the same way it asks for `sshd`, which only the host tests use.
- It costs the whole gate, not PCU alone. A failed group holds the pool until it has run again alone (000-KRN-0419), so after their first builds the other lanes wait for PCU's build to be repeated on x32-128: 175 s in round 255.

## Plan

`ci_local.sh` asks for Java when "models (TLC)" is chosen, and for `sshd` when one of the two host-test groups is. A run without `--group` chooses every group and asks for both, as before. Nothing is installed on PCU.

## Acceptance criteria

- [x] With no Java in `PATH`, `--only host --group "=build (x86)"` passes the check of the tools, while `"=models (TLC)"`, and a run of the whole part, still say `Missing: java`. Tried on 2026-12-23 with a `PATH` of everything but Java.
- [x] "build (x86)" passes on PCU. At 05370ce13 on 2026-12-24, with no `java` in its `PATH`: the tree built from nothing in 3,893 s (`--only x86`), then the same group through the host part, as the gate asks for it, on the built tree (`--only host`, 3 s).
- [ ] In a landing round PCU's lane builds and takes groups, and no build of its runs again.

## Related

[000-KRN-0419](../issues-done/000-KRN-0419-the-gate-under-reservations-and-its-stop-at-a-confirmed-failure.done) (PCU without aarch64 builds, the stop at a confirmed failure), 000-KRN-0418.
