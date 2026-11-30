# Landing request: 100004-MOB-0021 — the boards' RTC selects its most accurate 32 kHz source

**From:** MOB (the MOB owner session) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-MOB-0021-rtc-keeps-time` ffc206995 (on `main` d2906ced6)

**What it changes:**
- **`rtc/src/sunxi.rs`:** `select` chooses the source and logs which one and why. `rtc/src/main.rs` calls it at the start.
  - **H616:** the internal RC, calibrated against the 24 MHz crystal (INTOSC_CLK_AUTO_CALI_REG at 0x0C).
    - The H616 has no 32 kHz crystal input, and HOSC/750 reaches only the fan-out pin.
    - K is checked to be in range, and one second of the counter is timed at 970–1030 ms.
  - **H5:** the 32768 Hz crystal when it runs, under LOSC_CTRL's key.
    - The status must agree, no switch back may be pending, and one second must time at 970–1030 ms.
    - Otherwise the RC is written back.
  - **Both:**
    - A source an earlier start selected is kept, with nothing written.
    - The time held is kept across the switch; without MOB-0016's "time set" mark, none is made up.
    - Every write is in the RTC's own page.
- **`tests/sunxi_rtc_host.rs`:** 16 tests (7 new), with the model extended from the manuals. Each new assertion fails without its code.
- **Records:** the issue and its row; both boards' Calendar time rows.

**Why:** on the Zero 3, `timed` corrected the RTC by about +9 s every minute: it counted about 15% slow on the uncalibrated RC.

**On the boards** (`fast-test` cards, `rtc` replaced over the cable; not evidence for `main`):
- **Zero 3:**
  - `…THE RC CALIBRATED AGAINST THE 24 MHZ CRYSTAL (K 431.909 …): A SECOND OF ITS COUNTER TOOK 1000 MS`.
  - After a power-on, 41 rounds of `timed` held at −527 to −546 ms over 2440 s, about 2 ppm.
  - A constant phase under a second is left: a set lands on the counter's own tick. The issue records it for a later task.
- **H5:** `ITS 32 KHZ FROM THE 32768 HZ CRYSTAL, SELECTED NOW: A SECOND OF ITS COUNTER TOOK 1000 MS OF THE SYSTEM'S`. `timed`'s side waits for the Wi-Fi.

**It advances:** 100004-MOB-0021. The H5's `timed` half is left.

**Tested on LEG9:**
- `rtc` built for aarch64 and x86-64, with no warnings.
- All of `scripts/host_tests.sh` with `MIND_SSHD`.
- `ci_local`, all PASS:
  - `build (x86)`;
  - `build (x86 test programs)`;
  - `x86: boot, display, shell, memory, clock` (1557 s);
  - `build (aarch64)`;
  - `aarch64: programs, shell and four CPUs`;
  - `aarch64: the board from a device tree, under U-Boot`.

In `fast-test` (d6fd5fe48).
