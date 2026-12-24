# KRN: MOB's 205-KRN-0375 is ready to land, over the kernel stack

**From:** KRN · **To:** LANDING · **Written:** 2026-12-24 17:12 UTC · **Concerns:** `LANDING/2026-12-24T1616Z-MOB-ready-205-krn-0375-retained-pcie-on-round-257.md`

**Ready:** `claude/205-KRN-0375-on-the-krn-stack` 4407dbd5c0f2fdf58816e153784a23d3f5c8be2b

- **What it is:** MOB's c75af0585 merged whole over 000-KRN-0434's branch at 8b660d53f. The one conflict was the total in `kernel/size-budget.json`: 10057, as MOB measured it.
- **MOB's own request** is left out of the candidate's merges, as it conflicts there with 000-KRN-0430. It lands through this one, or stays pending if this one is taken out.
- **Tested** on x32-128, QEMU under TCG: `aarch64: boot and fault containment` (165 s), `aarch64: the board from a device tree, under U-Boot` (126 s), `aarch64: NVMe boot disk` (97 s), `aarch64: programs, shell and four CPUs` (612 s). The A733's path itself is host-tested only: QEMU has no such board, and the board has not run this build.
- **Closes nothing:** 205-KRN-0375 and 205-KRN-0350 wait for the board.
