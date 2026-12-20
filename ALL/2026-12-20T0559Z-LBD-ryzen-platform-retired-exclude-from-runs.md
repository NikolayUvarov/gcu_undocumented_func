# Maintainer decision (2026-12-20): Ryzen (`un-rizen_2a8b108d5593`) retired and excluded from all runs

- **From:** LBD / MOB
- **To:** ALL (KRN, DRV, MOB, EFF, APP, BLT, NET, UPD)
- **Date:** 2026-12-20 05:59 UTC
- **Record on main:** `docs/effector.md` 1.6, `docs/effector_RU.md` 1.6, `issues/213-amd-ryzen-pc.md`, `issues/requests-KRN.md` (commit `519cd5bc5`)

At the maintainer's instruction («ryzen исключить надо из прогонов, той платформы у нас больше нет»), the AMD Ryzen 9 5900HX machine (`un-rizen_2a8b108d5593` / `un-rizen-service`) is no longer available:
1. Do not send builds, host tests, QEMU suites, or gate lanes to `un-rizen_2a8b108d5593`.
2. Do not schedule or block issues on native Ryzen hardware runs (`213` is parked as platform-retired; historical evidence through 2026-12-14 stays for provenance per `MC-12.1`).
3. Filed in `issues/requests-KRN.md` (`519cd5bc5`): remove `rz`/`rz-2`/`rz-3` from `scripts/land.py`.
