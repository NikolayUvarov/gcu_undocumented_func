# 000-KRN-0452 — The Secure Boot group kept off PCU

**Type:** tools (the gate) · **Owner:** `KRN` · **Priority:** P3 · **Status:** in progress (2026-12-25) · **Blocked by:** — · **Roadmap:** track A (the gate) · **Constitution:** MC-12.1

**Found by:** KRN, in round 260's gate (r260, 2026-12-25)

## Problem

- The pool gave "x86: Secure Boot with our keys" to PCU at 09:07 UTC. It failed there in 2 s: `ModuleNotFoundError: No module named 'virt'` at `scripts/secure_boot.py:66`.
- PCU has no `python3-virt-firmware` (and no `pefile`): `apt-cache policy` there says `Installed: (none)`, `Candidate: 24.1.1-2~ubuntu22.04.1`. acc-1 and x32-128 have it. [docs/effector.md](../docs/effector.md) named the gap since PCU was set up, but the pool did not know it.
- A failed group holds the pool until it has passed alone (000-KRN-0419). No group started from 09:07:40 to 09:25:49, on any of the five lanes. The group then passed on x32 in 22 s.

## Plan

1. `KEPT_OFF` in `scripts/land.py` names the group for PCU. The group takes 22 s on the other machines, so nothing is lost by it.
2. `tests/land_test.py` checks that, and that every group in `KEPT_OFF` is still a group of `scripts/ci_local.sh`: a renamed group would be kept off nothing, silently.
3. [docs/effector.md](../docs/effector.md) and its Russian version say what PCU does not take.

Installing the package on PCU instead is the maintainer's to decide; the gate does not need it.

## Acceptance criteria

- [x] `tests/land_test.py` passes with the change, and its new check fails without it (2026-12-25, this session's container).
- [ ] A pool gate runs the group on another machine than PCU, with no second run.

## Related

[000-KRN-0439](000-KRN-0439-dev-ubuntu26-in-the-landing-gate.md) (what else is kept off PCU), [000-KRN-0419](../issues-done/000-KRN-0419-the-gate-under-reservations-and-its-stop-at-a-confirmed-failure.done) (a failed group holds the pool).
