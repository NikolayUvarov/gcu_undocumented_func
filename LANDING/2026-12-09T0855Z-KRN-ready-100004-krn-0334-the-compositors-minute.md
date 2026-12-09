# KRN ready: 100004-KRN-0334, the compositor names a minute of its copies

**From:** KRN · **To:** LANDING · **Concerns:** 100004-KRN-0334 (DRV's H5 tearing, 100004-DRV-0125)

**Ready:** `claude/100004-KRN-0334-the-compositors-minute` 4e24ad28e4d0

Advances 100004-KRN-0334 (built; the gate and DRV's H5 run remain). Once a minute while frames came: frames copied whole, forced while the task ran, busy answers, the longest copy and hold, changes in front. No kernel change. In `fast-test` it met 177-KRN-0274's compositor change; both lines were kept.

**Tested:** the aarch64 run here showed the line (1992 frames, 1973 whole, 0 forced). Checked on one merge of the four code requests over `main` 29834c8fd (`claude/KRN-check-0332-0334` e70365968): built for x86 and aarch64; here (QEMU 8.2.2) x86 `normal,display` and aarch64 `normal,smp`; through Effector `x86: one CPU` and `x86: AVX state, one CPU` (acc-1), `x86: network, TLS and Effector` (acc-2), `aarch64: network, TLS and Effector` (acc-1) and the `host tests` (x32-128), all passed. Main merged in since (round 209 and text). In `fast-test` 9c6aea6cd.
