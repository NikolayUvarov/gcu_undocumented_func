# Landing request: 100004-DRV-0125 phase 1 with 100004-DRV-0122 phase 1 — `sunxi_display` (Zero 3 HDMI, H5 page flip), out of the image until it is a boot image

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-30 · **Replaces:** `2026-11-30T1055Z-DRV-ready-100004-drv-0122-sunxi-display-phase-1.md`, which was returned in round 197 because it starts from `wm`'s menu with no window. This branch carries DRV-0122's commits.

**Ready:** `claude/100004-DRV-0125-h5-page-flip` 76893623d (`main` e411f0ea2 merged)

**What it changes over DRV-0122's 7ebfb65a8:**
- **The fix for round 197's return.** `sunxi_display` is taken out of `02_build.sh`'s `USER_CRATES` (1648038fe), so neither image holds `sunxi_display.elf` and `wm`'s menu does not list it. This was checked in `usb_root` and `aarch64_root`. Both host tests still build its hardware code, and KRN's boot image will put it back as a service.
- **An H5 flip mode** (`de2.rs`, `flip.rs`; `soc.rs`, `tcon.rs`, `main.rs`):
  - it takes U-Boot's DE2 scan-out as it is;
  - a flip writes OVL_UI's TOP_LADD, then GLB_DBUFFER=1, and is done when RDY reads 0;
  - TCON0 is only read.
- **`tests/sunxi_display_flip_host.rs`:** 14 cases; 44 of 44 mutations were caught.
- **Records:** the issue and its row.

**It advances:** 100004-DRV-0122 and 100004-DRV-0125. Neither runs on a board until KRN's parts (`KRN/…-DRV-for-100004-drv-0122-…` and `…-drv-0125-…`).

**Tested on LEG9:**
- `./02_build.sh`;
- `sunxi_display` built for x86-64 and aarch64 with no warnings;
- all of `scripts/host_tests.sh` with `MIND_SSHD` at 1648038fe. The one later code change is a one-line simplification, after which the flip test and the 44 mutations were run again.
- `ci_local` at 5b0819b9a, all PASS:

  | Group | Time |
  |---|---|
  | build (x86) | |
  | build (x86 test programs) | |
  | x86: the window manager | 751 s |
  | build (aarch64) | |
  | aarch64: programs, shell and four CPUs | |

In `fast-test` (73a8c087c).
