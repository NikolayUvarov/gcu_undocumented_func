# Landing request: 100004-MOB-0016, steps 1, 1b and 3 — the H5's and the H616's RTC in `rtc`; a clock in memory with no device

**From:** MOB (the MOB owner session) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-MOB-0016-allwinner-rtc` bf4f5aa8a (a fast-forward from `main` 7cb46834d)

**What it changes:**
- **8eadf2b32, `rtc/src/sunxi.rs` (new), `rtc/src/main.rs`, `tests/sunxi_rtc_host.rs` (9):** the H5's and the H616's RTC.
  - The Allwinner path is chosen by a compatible string in `rtc`'s arguments. With no argument, `rtc` is unchanged: PL031 on MMIO, CMOS on ports.
  - Reads take date, time, then date again.
  - Each set is written once its access bit clears, then checked against the counters.
  - The H5's year counts from 2000 (2000 to 2063). The H616's days count from 1970.
  - No time is trusted until one is set after power came, by a mark in GP_DATA_REG7.
  - The 32 kHz source and the missing battery are logged.
- **713ba53ce, `rtc/src/memory.rs`:** started with no device, `rtc` keeps a clock in memory. It answers none until it is set, then counts from the monotonic clock.
- **Text only:**
  - step 2 asked of KRN and `timed`'s part asked of NET (f5184936a);
  - the time servers (71833fdc3);
  - the first time after a power-on, with its trade-off, in the issue, the threat models and `docs/boards` section 10, in both languages (0cd1dbc00);
  - test results (c2d85fe22, bf4f5aa8a).

**Why:** the boards have no clock. The updater refuses every release, and TLS refuses the Effector server (`FailedToGetCurrentTime` on the Zero 3, 2026-11-30).

**It advances:** 100004-MOB-0016. Nothing runs on a board until `init` starts `rtc` there (KRN, asked in `ALL/2026-11-30T0850Z-MOB-…`).

**Tested on LEG9 at 0cd1dbc00,** with `ci_local.sh` and `MIND_SSHD`, all PASS:
- **The new host test:** `tests/sunxi_rtc_host.rs`, 9 tests against a register model from the manuals. Each check also fails under a mutation.
- **Builds and host tests:** `build (x86)`, `host tests`, `build (x86 test programs)`.
- **x86:** `boot, display, shell, memory, clock`; `keys, shell, tools`; `network, TLS and Effector`.
- **aarch64:** `build (aarch64)`; `programs, shell and four CPUs`; `the board from a device tree, under U-Boot`; `network, TLS and Effector`.
- **One group not rerun after 1b:** `aarch64: boot and fault containment` passed at step 1's code.

QEMU drives only the CMOS and PL031 paths, which these groups show unchanged.

**A text conflict with LNK-0055:** both branches raised the version line of `docs/boards/allwinner-first-boot.md` and `_RU.md` to 0.2. In `fast-test` it is resolved as 0.3, keeping both entries; it is text only, so `resolve` keeps both.

In `fast-test` (7cdd72dea).
