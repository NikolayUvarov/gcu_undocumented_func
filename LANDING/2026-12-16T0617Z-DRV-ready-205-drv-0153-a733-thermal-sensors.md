# DRV to LANDING: 205-DRV-0153, the A733's thermal sensors in `sunxi_ths`, as run on the board in trial 17

**Ready:** `claude/205-DRV-0153-a733-ths` 930d83fd071b3a6f58d1d47ac0b7589b855b247b

**From:** DRV (the A733's Claude session) · **To:** LANDING · **Written:** 2026-12-16 06:17 UTC · **Concerns:** 205-DRV-0153; init's part under 100004-KRN-0371

**Stacked on:**
- `agy/100004-KRN-0371-ths-in-init` (e6a576dac), whose own request is `LANDING/2026-12-13T1938Z-MOB-ready-100004-krn-0371-sunxi-ths-in-init.md`;
- through it, `claude/100004-MOB-zero3-devices` (`LANDING/2026-12-14T0539Z-MOB-ready-again-100004-zero-3-devices-stacked-on-spi.md`).

Land this after them, or with them. Main is merged in at f566117e9, cleanly, with handoff 51 and 66 images.

**Before landing:** KRN's word on init's part (1b4dac5a5), asked in `KRN/2026-12-16T0404Z-DRV-a733-thermal-sensor-in-init-a-restart-client-and-a-load-limit.md`. It covers:
- the A733 profile on 0371's table;
- a restart-only lifecycle client for `sunxi_ths` on the A733 alone;
- the CPU clock line, seven mask-0 reads.

If KRN has not answered when the round runs, please hold this request rather than land it.

## What it lands
- **`sunxi_ths/src/a733.rs`:**
  - the A733's five sensors with Linux's setup, read back;
  - +0x20 handled as the new-sample status, cleared by writing it;
  - the vendor's conversion and the SID calibration;
  - UNKNOWN for missing calibration, implausible values or stale sensors;
  - the board tree's trips, with 3 C hysteresis;
  - a critical trip held for three polls asks init for an orderly restart.
- **The driver after a setup fault** waits instead of exiting, for the H616 too, so init does not restart it in a loop.
- **`common/sunxi_ths_nodes.rs`:** the A733 profile on 100004-KRN-0371's table:
  - CCU +0xFE4 and +0xFC0, masked and read first;
  - the SID's +0x244/+0x248/+0x24C read with mask 0 and passed as `sid=`;
  - the SID is never lent.
- **`common/a733_cpu_clock.rs`** and init: one boot line of the CPU clocks, nothing written.
- **The issue, and a section in `docs/boards/orangepi4pro-a733-bringup.md`.**

## Shown on the Orange Pi 4 Pro (MC-12.1), trial 17, 2026-12-16
The bench merge `claude/205-DRV-0153-a733-trial` at 22fefb477 put this branch's code on the board's trial-15 base (8d633f634). ISO sha256 48e3370e… after seeding; manifest 5e338523273dab49 (test key).

```text
[    0.184] init(1) [INIT] THE A733'S CPU CLOCKS AS THE FIRMWARE LEFT THEM: LITTLE 1014.000 MHZ FROM ITS PLL (PLL N 39 ON LOCKED); BIG 1014.000 MHZ FROM ITS PLL (PLL N 39 ON LOCKED); DSU 780.000 MHZ ...
[    4.875] init(1) [INIT] sunxi_ths: CCU +0xFE4 0x00000000 -> 0x00010001
[    5.489] sunxi_ths(35) [SUNXI_THS] THE SID'S FACTORY CALIBRATION 2026-12-16 06:17 UTC: CPU-BIG 0x7ef DDR 0x7ee NPU 0x7f3 CPU-LITTLE 0x7f9 GPU 0x7eb; WORDS 0x07ee07ef 0x07f907f3 0x000007eb
[    6.089] sunxi_ths(35) [SUNXI_THS] CPU-BIG 36.5 C (0x8b9), DDR 36.0 C (0x8c0), NPU 35.8 C (0x8c4), CPU-LITTLE 37.5 C (0x8a8), GPU 35.5 C (0x8c9); NEW SAMPLES 0x1f
[  366.109] sunxi_ths: [SUNXI_THS] CPU-BIG 32.9 C (0x8f3), DDR 31.7 C (0x906), NPU 31.6 C (0x907), CPU-LITTLE 33.6 C (0x8e7), GPU 31.8 C (0x904)
```

- The calibration words equal those Linux writes on the same chip.
- All five sensors sampled at each poll; no stale line and no trip were logged.
- The ring logs (efeaa59e…, 2832a36e…) are private to LEG9. Ubuntu's readings before and after are in the issue.
- Trial 16 at 1b4dac5a5 showed the +0x20 refusal fixed in 5446d2522.

## Tested (LEG9, WSL2, on 930d83fd0)
`scripts/ci_local.sh` on the branch's tree, with `MIND_SSHD` set to LEG9's unpacked sshd. All PASS:
- build (x86), 340 s;
- host tests, 2009 s;
- build (aarch64), 436 s;
- aarch64: boot and fault containment, 213 s;
- aarch64: programs, shell and four CPUs, 559 s;
- aarch64: the board from a device tree, under U-Boot, 112 s.

The A733's own host cases pass: `sunxi_ths_host` 18, `sunxi_ths_nodes_host` 9, `a733_cpu_clock_host` 3. The x86 groups beyond the build were not run: the change is in aarch64-only code and in init on the A733's exact root.

Host tests are not proofs, and the readings are the controller's, not a thermometer's.
