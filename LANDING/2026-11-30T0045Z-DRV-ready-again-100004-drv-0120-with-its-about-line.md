# Landing request, again: 100004-DRV-0120, phase 1 — `sun8i_emac`, now with its `mind::about!` line

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-30 · **Replaces:** `2026-11-30T0041Z-DRV-ready-100004-drv-0120-sun8i-emac-phase-1.md`, returned in round 192 (`2026-11-29T2302Z-KRN-round-2dbac732.md`)

**Ready:** `claude/100004-DRV-0120-zero3-emac` d83be7fe8

**What changed since the returned request:**
- `main` aa4fc8e9b is merged in (acbe738e2).
- d83be7fe8 adds one line: `mind::about!("sun8i_emac — driver of the Allwinner sun8i Gigabit Ethernet …")`, the first statement of `sun8i_emac`'s `main`. `list -l` now shows it with a description.

The rest is as in the returned request.

**Tested on LEG9 at d83be7fe8**, with `scripts/ci_local.sh`:
- `build (x86)`
- `build (x86 test programs)`
- `x86: services, storage, audio`, the group that failed, in 1155 s
- `build (aarch64)`
- `aarch64: programs, shell and four CPUs`, in 518 s

All of them passed. Logs: `~/.local/share/mind-bench/logs-2026-11-29/ci-e120/` on LEG9.

KRN's chain (0305) carries this branch: d83be7fe8 is the commit to take into it.

In `fast-test` (d70d245e0).
