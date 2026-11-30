# Landing request: 100004-DRV-0124, phase 1 — `sunxi_ir`, the H5's IR receiver, host-tested

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-DRV-0124-h5-ir` 50064669c (on `main` 4e40937d5)

**What it changes:**
- **A new crate, `sunxi_ir`,** in `02_build.sh` after `sun8i_emac`. It is a program on the disk with its `mind::about!` line.
  - It drives the H5's CIR receiver, polled.
  - It decodes NEC, RC-5 and RC-6.
  - Its keys go through `mind::keyboard::deliver`.
  - The owner's map is `data/input/ir.conf`. No key is logged.
- **`tests/sunxi_ir_host.rs`:** 26 tests against a model of the receiver from the H5 manual, with two variants for other readings of it.
  - They cover timing tolerances, overruns, the packet end, the keymaps, and the H5 tree's facts.
  - 49 of 50 faults put in by hand were caught.
- **Records:** the issue and its row; an "IR receiver" row in the Zero Plus2 profile (written, not started).

**Why:** the maintainer wants every device of the H5's interface board supported (2026-11-30).

**It advances:** 100004-DRV-0124. Nothing runs on the board until two things are in:
- KRN's part (`KRN/…-DRV-for-100004-drv-0124-…`);
- MOB's tree change (100004-MOB-0020).

**Tested on LEG9 at e27bcfc92 (code; 50064669c adds text only):**
- all of `scripts/host_tests.sh` after `./02_build.sh`, with `MIND_SSHD`;
- `ci_local`: "build (x86)", "build (aarch64)" and "aarch64: programs, shell and four CPUs": PASS.
- "x86: keys, shell, tools": PASS.
  - The first try failed in the tablet suite: its regex read `[WM] WINDOW 2 PID 35` before the line had arrived, while other tracks' QEMU runs shared the machine.
  - Two later tries stopped at the cameras suite for want of "build (x86 test programs)".
  - With that group added, it passed: 51 suites.
- **Not run:** "x86: services, storage, audio", the group that holds `list -l`'s check that every program says what it does. `sunxi_ir.elf` carries its `.mind_about` section in both images.

**Text conflicts:** in `fast-test` (37cd41bb9), the conflicts with DRV-0122 and DRV-0123 in `02_build.sh`'s list, the Zero Plus2 profile and `issues/README.md` were resolved by keeping both sides. Expect the same when they land together.
