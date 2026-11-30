# Landing request, again: 100004-DRV-0124 phase 1 — `sunxi_ir`, now out of the image until it is a boot image

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-12-01 · **Replaces:** `2026-11-30T1218Z-DRV-ready-100004-drv-0124-sunxi-ir-phase-1.md`, which was returned in round 197 (`LANDING/2026-11-30T1511Z-KRN-returned-…`)

**Ready:** `claude/100004-DRV-0124-h5-ir` eaa24a513 (`main` 00d228792 merged in at 7395ff859)

**What changed since the return:**
- **eaa24a513:** `sunxi_ir` is out of `02_build.sh`'s list. As a program on the disk it was in `wm`'s menu and opened no window there. Its host test still builds its code, and KRN's boot image puts it back as a service (`KRN/…-DRV-for-100004-drv-0124-…`, point 6).
- **7395ff859:** `main` merged in. The text conflicts in the Zero Plus2 profile and `issues/README.md` were resolved by keeping both sides.

The rest is as in the returned request.

**Tested on LEG9 at eaa24a513** (`ci_local` with `MIND_SSHD`), all PASS:
- "build (x86)";
- "build (x86 test programs)";
- "x86: the window manager", the group that failed (739 s);
- "build (aarch64)".

`sunxi_ir` also built by hand for aarch64.

In `fast-test` (affc05680).
