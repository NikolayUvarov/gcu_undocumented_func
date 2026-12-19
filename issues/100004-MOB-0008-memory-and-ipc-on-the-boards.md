# 100004-MOB-0008 — The existing suites on the boards: MIND Core in 512 MiB and in 2 GiB

**Type:** tests on hardware · **Owner:** `MOB` · **Priority:** P2 · **Status:** in progress (2026-12-13: check 35/0/6, kbench and bench recorded on the H5, exact main; programs until memory ends and the Zero 3 left) · **Blocked by:** [100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md) (tests driven over the link) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-3.1, MC-5.1, MC-12.1, MC-12.2

## Problem

The QEMU suites (`smp`, `heap`, `services`, `bench`, `store`) ran only on emulated CPUs. The boards are the first real Cortex-A53 cores:
- 512 MiB on the H5;
- 2 GiB on the H618, the PinePhone's smaller memory.

The handoff asks for the 2 GiB capability table, IPC throughput and sandboxes there.

## Plan

1. **The suites' checks driven over the link** (`run` and `log` through effector485), as on the MacBook:
   - the frame pool's size against the UEFI map;
   - the heap's and the scheduler's checks;
   - `bench`'s IPC round trips and throughput;
   - applications started until memory ends, with the system still answering.
2. **The numbers recorded** for each board. They are measurements, not guarantees, and not the phone's (MC-12.1, 12.2).
3. **What fails** goes to `KRN` as a request.

## Acceptance criteria

- **The checks listed in step 1 pass on both boards,** or each failure is a recorded request.
- **`bench`'s results** are kept in this issue with the board's configuration.


### Board run on the H5, 2026-12-13 (MC-12.1)

On release **202612130843**, exact `main` 7ffb81e37, installed through Effector (operation `20261213084400.337561922_001223`, slot B confirmed 40 s after ready) on the maintainer's Orange Pi Zero Plus 2 H5 with its expansion board and its card (U-Boot 2026.10 of Oct 05 2026, TF-A BL31 v2.15.0, SDHC MID 0x28 OEM "BE", 30535 MiB), Wi-Fi CoolNet2 on channel 8; console FTDI on LEG9 COM16 at 115200; system log `log:boot0110.log` and the console's capture in the bench's archive (`logs-2026-12-13/h5/`), through the link's `run` (the shell refuses `check` and the benches as lines from the link):
- `check`: **35 passed, 0 failed, 6 skipped** of 41 in 14.3 s (skipped: RNDR absent; `ram:` and `data/` not writable to it; no lifecycle client; no PCI; no flow grant), among them the kernel's IPC, capabilities, quota and fault containment, the boot's signature, the RTC, sleeps, the volumes' consistency, the codec's tone and microphone.
- `kbench --quick` (21 measurements, 0 failed): empty call 569 ns; IPC call and reply 39.7 µs, with a lent page 95.2 µs; mint and drop 6.83 µs; revoke 10000 nodes 25.0 ms; a page taken and freed 141 µs; 1 MiB touched at 219 MiB/s; a program started 56.0 ms; sleep 1 ms 1.03 ms.
- `bench --quick` (8, 1 failed: `vfs_server: attributes` 200 of 200 refused to a program started by the link, which holds no file scope there): SHA-256 at 223 MiB/s, `rtc` 37.6 µs, `audio_gw` 33.5 µs, `loader: inspect` 18.6 ms.
- `free`: 406 MiB in the frame pool, 295 free with 41 tasks.
These are measurements of this board and build, not guarantees (MC-12.2). Left: programs started until memory ends; the Zero 3's numbers (its session's).

## Related

[100004-MOB-0002](../issues-done/100004-MOB-0002-the-first-boot-on-the-h5.done), [100004-MOB-0003](../issues-done/100004-MOB-0003-the-first-boot-on-the-h618.done), [176](176-test-and-performance-utilities.md).
