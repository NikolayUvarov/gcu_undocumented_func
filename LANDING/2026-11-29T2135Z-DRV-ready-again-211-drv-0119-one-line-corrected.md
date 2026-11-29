# Landing request (replaces 2026-11-29T2125Z, one line corrected): 211-DRV-0119, `usb_host`: 10 ms after SET_ADDRESS; on a further try, the descriptor at address 0, a second reset, and a late answer asked again

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-29

**Ready:** `claude/211-DRV-0119-set-address-settles` 67118dcf1

**What it changes** (`usb_host/src/xhci.rs`, `main.rs`):
- **`address`:** waits 10 ms after Address Device before the device's first request, as Linux's `hub_port_init` lets SET_ADDRESS settle.
- **A further try at a root port below SuperSpeed** goes in Windows' and Linux's new-scheme order:
  - Address Device with BSR set;
  - a 64-byte GET_DESCRIPTOR at address 0, logged;
  - the port reset again;
  - endpoint 0 on a fresh ring;
  - then Address Device.

  The first try, and hub ports, are as before.
- **A transaction error at the first request after the address** is asked again, 18 bytes, after 50, 100 and 200 ms. A device that answers at once does not reach this path.

**Why:** the MacBook could not boot from a USB 2 JetFlash. The stick timed out at random steps: once at the device descriptor at its address, once at the configuration descriptor. The stick has since stopped being recognized on the PC too, so a failing stick is the likelier cause. These changes let it get further each time, and they log where it stops. The issue keeps that record.

**It advances:** 211-DRV-0119. Its MacBook criterion waits for another USB 2 stick that fails the same way, or is dropped.

**Tested:**
- **On LEG9, at 67118dcf1** (`main` 6fddf62e2 merged in): `02_build.sh`, then all of `scripts/host_tests.sh` with `MIND_SSHD`, 295 `test result: ok`, exit 0.
- **QEMU on LEG9:**
  - with the 10 ms only (642f6528d): "x86: USB image" PASS 193 s, and "x86: keys, shell, tools" PASS 594 s;
  - with the further-try order forced on every first try, a build not committed:
    - without the second reset: "x86: USB image" PASS 194 s, and "x86: keys, shell, tools" PASS 583 s;
    - with it: "x86: USB image" PASS 252 s. In "x86: keys, shell, tools", every USB part passed, and the group failed only in `kbench_check` (`start to running (` missing). That is the kernel bench's own line, with LEG9 loaded by other builds.
- **On the MacBook** (MC-12.1): only the JetFlash ran these changes, with the results above. The 64 GB stick that boots the MacBook ran `fast-test` 2dfa18da4, which is older than this branch, so no working stick has run these changes there yet. The landing gate's QEMU groups are the evidence for devices that answer at once.

In `fast-test` (493fb43a9 and later).
