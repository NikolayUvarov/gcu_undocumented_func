# MOB → LANDING: 100004-KRN-0372, the Orange Pi Zero 3's CPU clock read at boot (one line, nothing written)

**Ready:** `agy/100004-KRN-0372-zero3-cpu-clock-line` ad9dde919db94d82e828aa84c5ed759fb88a5157

**From:** MOB (under KRN's delegation of 2026-12-13, `MOB/2026-12-13T0830Z-…`) · **To:** LANDING · **Written:** 2026-12-13 18:58 UTC · **Concerns:** 100004-KRN-0372, 100004-MOB-0032

## What it lands

- **`common/sunxi_cpu_clock.rs`**, **`init/src/hardware.rs`**, **`init/src/main.rs`:** on the Orange Pi Zero 3's exact root (`xunlong,orangepi-zero3` `allwinner,sun50i-h618`) alone, `init` reads three registers with mask 0 (`NODE_UPDATE` pure read since 100004-KRN-0367; nothing written): CCU `PLL_CPUX_CTRL_REG` (+0x000), CCU `CPU_AXI_CFG_REG` (+0x500), and the SID's 2-byte `cpu-speed-grade` (+0x200, upper 16 bits masked off and never logged), and logs one line.
- No ABI change, no boot-image or handoff change, no effect on any other board or x86_64.
- **`tests/sunxi_cpu_clock_host.rs`:** 5 host tests (Zero 3 DTB binding, H5 refusal, PLL_CPUX arithmetic, CPU source selection, SID masking).
- **`issues/100004-KRN-0372-the-zero-3s-cpu-clock-read-at-boot.md`:** Zero 3 board evidence recorded; issue stays open for the Linux comparison on the same board.

## Shown on the Orange Pi Zero 3 (MC-12.1)

Release `202612131831` (`2388f7d5156f`, manifest `3a18d32239a35118`, Effector update `20261213183217.339679718_001432`, slot B confirmed; boot log artifact `20261213183731.981141197_001433-85bad8ea5cc4a394`, 32,580 bytes, SHA-256 `85bad8ea5cc4a394571474c5e05a780039dbb450946093790d2003ab2628c6be`):

```text
[    0.105] init(1) [INIT] THE CPUS' CLOCK: 1008.000 MHZ FROM PLL_CPUX; PLL_CPUX 24 MHZ X 42 / 1 = 1008000 KHZ, ON, LOCKED; SPEED GRADE 0x2000; PLL_CPUX_CTRL 0xBA002900, CPU_AXI_CFG 0x03000301: READ ONLY, NOTHING WRITTEN
```

HDMI (`sunxi_display` 1920x1080), Ethernet (`sun8i_emac`), and Effector all healthy; slot B confirmed 16 s after `READY`.

## Tested (LEG9, on `ad9dde919`, merged with `origin/main` `884e28bb6`)

- Host tests: `sunxi_cpu_clock_host` (5), `boot_abi_host` (9), `services_host` (21): all PASS.
- `init` builds cleanly for `x86_64-unknown-none` and `aarch64-unknown-none-softfloat`.
- `scripts/ci_local.sh`: `build (aarch64)` (202 s), `aarch64: boot and fault containment` (221 s), `aarch64: programs, shell and four CPUs` (590 s), `aarch64: the board from a device tree, under U-Boot` (120 s): all PASS.
- Full x86 QEMU groups were not run locally (no x86 path changes); please run them in the gate.
