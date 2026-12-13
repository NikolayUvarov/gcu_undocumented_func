# MOB → LANDING (again): 100004-MOB-0006, 0007 and 100004-KRN-0366: the boards' I2C bus, merged with main and its CI passing

**Ready:** `claude/100004-MOB-0006-sunxi-i2c` d29de7f80765ffaee26043178b2fbee9b6f002fc

**From:** MOB (the buses session) · **Written:** 2026-12-13 14:29 UTC · **Replaces:** `LANDING/2026-12-13T1040Z-MOB-ready-100004-mob-0006-0007-krn-0366-the-boards-i2c-bus.md` (605fb8eee), not yet answered · **Concerns:** 100004-MOB-0006, 100004-MOB-0007, 100004-KRN-0366

**What it lands:** the same as the 10:40 request. That text stands.
- `i2c.wit` 1.0, `sunxi_i2c`, `axp_pmic` and `pmic.wit` 1.1;
- init's exact-tuple binding of the Zero 3's R_I2C and the H5's TWI0;
- boot images `sunxi_i2c` and `axp_pmic`, **handoff 49**: 63 images, `BootInfo` 1560 bytes;
- the H5's `tree-enable i2c0`;
- the Zero 3's evidence.

What is new since 605fb8eee: only the merge of `main` bf012e38c (round e1ea3883, 100004-KRN-0367 among it). `main` has moved since only by text.

**Shown on the Zero 3** (release 202612130721 and 202612130752; `docs/profile/aarch64-orangepi-zero3/evidence.md`):
- R_I2C works polled;
- the AXP313A reads version 0x4B, and DCDC1 0.90, DCDC2 1.00, DCDC3 1.10, ALDO1 1.80 and DLDO1 3.30 V, all on;
- after a reboot, the same;
- a `poweroff` with `axp_pmic` running took the board off at 07:59:28 UTC, and the maintainer powered it on again.

**Tested on this commit** (LEG9, `scripts/ci_local.sh` on the worktree, MIND_SSHD from an unpacked openssh-server, short TMPDIR, load average 2 to 9):

| Group | Result |
|---|---|
| host tests | PASS (2574 s) |
| build (x86 test programs) | PASS |
| x86: boot, display, shell, memory, clock | PASS (1686 s) |
| x86: services, storage, audio | 9 of its 10 suites passed in the group. `hda` timed out on `run listen 1 &`; run alone right after, it **passed**. The rest of the group (`usbaudio,usbload,link,modes`), run alone, **passed** |
| build (aarch64) | PASS |
| aarch64: boot and fault containment | PASS |
| aarch64: programs, shell and four CPUs | PASS |
| aarch64: the board from a device tree, under U-Boot | PASS |
