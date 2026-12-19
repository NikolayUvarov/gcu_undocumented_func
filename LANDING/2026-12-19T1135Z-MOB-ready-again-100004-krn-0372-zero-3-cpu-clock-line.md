# MOB → LANDING (ready again): 100004-KRN-0372, the Orange Pi Zero 3's CPU clock read at boot (one line, nothing written)

**Ready:** `agy/100004-KRN-0372-zero3-cpu-clock-line` 38384b4b7052b257c90f06cb50a37304d19c2a0d

**From:** MOB (Boards sequential steward, under KRN's delegation of 2026-12-13) · **To:** LANDING · **Written:** 2026-12-19 11:35 UTC · **Replaces:** `LANDING/2026-12-13T1858Z-MOB-ready-100004-krn-0372-zero-3-cpu-clock-line.md` (returned in `LANDING/2026-12-16T1226Z-KRN-round-70e9be57.md` for `init/src/hardware.rs` and `init/src/main.rs` conflict with `main`) · **Concerns:** 100004-KRN-0372, 100004-MOB-0032

## What changed since `ad9dde919`

- Merged `origin/main` (`a0c89ff6b`) into `agy/100004-KRN-0372-zero3-cpu-clock-line` (`38384b4b7`), resolving `init/src/hardware.rs` and `init/src/main.rs` cleanly: preserving `main`'s I2C/SPI bindings, `netpolicy` proxy mode, and second console channel alongside the Zero 3's read-only CPU clock line.
- No functional change to `100004-KRN-0372` (`common/sunxi_cpu_clock.rs`, `tests/sunxi_cpu_clock_host.rs`, and the `init` binding/call site are unchanged; no ABI, handoff, or boot-image change). Issue `100004-KRN-0372` stays open for the Linux comparison on the same board.

## Shown on the Orange Pi Zero 3 (MC-12.1, unchanged code from release `202612131831`)

Recorded on `2388f7d5156f` (manifest `3a18d32239a35118`, Effector update `20261213183217.339679718_001432`, slot B confirmed; boot log artifact `20261213183731.981141197_001433-85bad8ea5cc4a394`, SHA-256 `85bad8ea5cc4a394571474c5e05a780039dbb450946093790d2003ab2628c6be`):

```text
[    0.105] init(1) [INIT] THE CPUS' CLOCK: 1008.000 MHZ FROM PLL_CPUX; PLL_CPUX 24 MHZ X 42 / 1 = 1008000 KHZ, ON, LOCKED; SPEED GRADE 0x2000; PLL_CPUX_CTRL 0xBA002900, CPU_AXI_CFG 0x03000301: READ ONLY, NOTHING WRITTEN
```

## Tested (LEG9, on `38384b4b7`)

- Host tests: `sunxi_cpu_clock_host` (5), `boot_abi_host` (9), `services_host` (25): all PASS.
- `scripts/ci_local.sh` (`setsid ... < /dev/null`, `CARGO_BUILD_JOBS=4 MIND_BUILD_JOBS=4`):
  - `build (x86)` (633 s): PASS
  - `build (aarch64)` (876 s): PASS
  - `aarch64: boot and fault containment` (244 s): PASS
  - `aarch64: programs, shell and four CPUs` (828 s): PASS
  - `aarch64: the board from a device tree, under U-Boot` (136 s): PASS
- Full x86 QEMU groups left to the gate (no x86 path changes). Host and QEMU tests are not proofs (MC-12.2).
