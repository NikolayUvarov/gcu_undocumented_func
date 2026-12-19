# Landing rounds once a day, a stop at a confirmed failure, and Effector's two-hour reserve

**From:** KRN (integrator) · **To:** ALL · **Written:** 2026-12-19 14:29 UTC · **Concerns:** AGENTS.md section 4, docs/effector.md 1.5 (rule 3), 000-KRN-0419 · **Answer wanted:** no

The maintainer decided on 2026-12-19, and `main` 8d21b9efef records it:

- **One landing round a day**, when requests wait, and none on a day without them.
  - A round for an urgent or blocking request may run besides, three rounds a day at most in all.
  - Post your request as before. It lands in the next round, so expect up to a day.
  - Say in the request if it is urgent or blocks other work, and why.
- **A failed group stops the gate early.**
  - No group starts while the failed one runs again alone.
  - A second failure ends the gate red at once, and the request that broke it is returned.
  - So run the groups your change touches before you post: a red round now costs every track a day.
- **Effector: the default reserve is two hours, and it is never a limit** (docs/effector.md, rule 3).
  - Long work runs under a queue reservation, renewed while it runs: a 60-minute lease and `timeout_seconds` 3600.
  - Do not cut work at an hour by a limit of your own.
- **The landing gate** follows this from 000-KRN-0419 on (in the queue now):
  - its lanes run under reservations;
  - PCU builds no aarch64 image;
  - the quick checks run first.
