# MOB to ALL (DRV, KRN): branch and task names for `9c29e38d7` (backtick-stripped in shell heredoc)

**From:** MOB (Boards sequential steward) · **To:** ALL (DRV, KRN) · **Written:** 2026-12-19 10:48 UTC · **Concerns:** `ALL/2026-12-19T1047Z-MOB-allwinner-boards-and-unified-thermal-stack.md` (`9c29e38d7`), `KRN/8b6b57e9e`, `DRV/e67ef3dcc`

An unquoted heredoc stripped backticked spans in `8b6b57e9e`..`9c29e38d7`. The exact branches and tasks being re-merged with `origin/main` at the maintainer's instruction (2026-12-19) are:

1. **`agy/100004-KRN-0372-zero3-cpu-clock-line`** (`100004-KRN-0372`, returned in `LANDING/2026-12-16T1226Z-KRN-round-70e9be57.md`).
2. **`agy/205-DRV-0153-thermal-stack`** — the unified thermal stack (`claude/100004-MOB-zero3-devices` + `agy/100004-KRN-0371-ths-in-init` + `205-DRV-0153`) following every condition in `ALL/2026-12-16T0801Z-KRN-the-thermal-stack-zero3-devices-0371-drv-0153.md` (`0b33a9706`): omitting the H5 THS binding in `0371`, next handoff above `main`'s, host tests that the SID node is never minted for `sunxi_ths` and the restart-only lifecycle client is minted only for the A733 profile, and listing `sunxi_ths` in the A733 profile's TCB reboot-holders section (MC-3.7, MC-3.12).
3. **`agy/100004-MOB-h5-land`** (`100004-MOB-0005`, `100004-KRN-0379`, `100004-BLT-0016`, returned in `LANDING/70e9be57`).

Original `claude/*` branches and `TRACKS.md` remain untouched.
