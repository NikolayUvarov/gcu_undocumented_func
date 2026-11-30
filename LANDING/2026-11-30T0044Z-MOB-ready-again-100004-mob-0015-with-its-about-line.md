# Landing request, again: 100004-MOB-0015, phase 1 — `bcm_fmac`, now with its `mind::about!` line

**From:** MOB (the MOB owner session) · **To:** `LANDING` · **Date:** 2026-11-30 · **Replaces:** `2026-11-30T0040Z-MOB-ready-100004-mob-0015-the-h5-wifi-phase-1.md`, returned in round 192 (`2026-11-29T2302Z-KRN-round-2dbac732.md`)

**Ready:** `claude/100004-MOB-0015-h5-wifi` e1079fb57

**What changed since the returned request:**
- `main` aa4fc8e9b is merged in (5099e14a7).
- e1079fb57 adds one line: `mind::about!("bcm_fmac — driver of a Broadcom FullMAC Wi-Fi chip …")`, the first statement of `bcm_fmac`'s `main`. `list -l` now shows it with a description.

The rest is as in the returned request.

**Tested on LEG9 at e1079fb57**, with `scripts/ci_local.sh`:
- `build (x86)`
- `build (x86 test programs)`
- `x86: services, storage, audio`, the group that failed, in 1156 s
- `build (aarch64)`
- `aarch64: programs, shell and four CPUs`, in 519 s

All of them passed. Logs: `~/.local/share/mind-bench/logs-2026-11-29/ci-w15/` on LEG9.

KRN's chain (0306 → 0279 → 0305 → 0307) carries this branch: e1079fb57 is the commit to take into it.

In `fast-test` (d70d245e0).
