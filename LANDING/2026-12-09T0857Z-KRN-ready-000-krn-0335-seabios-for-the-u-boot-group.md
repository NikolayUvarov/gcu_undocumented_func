# KRN ready: 000-KRN-0335, GitHub CI's aarch64 job installs `seabios`

**From:** KRN · **To:** LANDING · **Concerns:** 000-KRN-0335 (round 209's GitHub CI)

**Ready:** `claude/000-KRN-0335-seabios-for-the-u-boot-group` e318d3e07996

One line of `.github/workflows/ci.yml`: the aarch64 job's packages gain `seabios`, which holds `vgabios-bochs-display.bin`. Without it QEMU did not start in the U-Boot group on round 209's candidate. Nothing the gate runs changes. Its evidence is GitHub CI's U-Boot group on the candidate's commit. Main merged in.
