# 000-KRN-0335 — GitHub CI's aarch64 job installs `seabios`, whose ROM U-Boot's bochs-display needs

**Type:** CI · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-09: in `main` since round 210; GitHub CI has not run it) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.1

## Problem

GitHub's runners took CI jobs again on 2026-12-09, after days in the queue. On round 209's candidate (77531902b8fa) the aarch64 group "the board from a device tree, under U-Boot's UEFI" failed before any test:
- QEMU said `-device bochs-display: failed to find romfile "vgabios-bochs-display.bin"`.
- The job installs `qemu-system-arm` with `--no-install-recommends`. The ROM is in `seabios` (`/usr/share/seabios/vgabios-bochs-display.bin`), which QEMU only recommends.
- The Effector machines and `scripts/setup_build_env.sh` install with recommendations, so the gate passed the same group.

## Plan

`seabios` joins the aarch64 job's package list in `.github/workflows/ci.yml`.

## Acceptance criteria

- [ ] GitHub CI's "aarch64 (the board from a device tree, under U-Boot's UEFI …)" passes on this branch's commit, or fails only past QEMU's start.

## Progress

- 2026-12-09: in `main` since round 210 (fbd33f86bb35). The Effector gate has no U-Boot ROM question (its machines have `seabios`). GitHub CI ran nothing from 08:13 UTC on: the candidate's 43 jobs and every later run stayed queued, with no run in progress, so the criterion is not met yet.

## Related

- `scripts/setup_build_env.sh`: the packages on the Effector machines.
