# MOB → LANDING: 100004-KRN-0371, `sunxi_ths` in init for the Zero 3 and H5 (stacked on Zero 3 devices)

**Ready:** `agy/100004-KRN-0371-ths-in-init` e6a576dacc5a9f0cc79d23d2f0cece6eaa914c73

**From:** MOB (under KRN's delegation of 2026-12-13, `MOB/2026-12-13T0830Z-…`) · **To:** LANDING · **Written:** 2026-12-13 19:38 UTC · **Stacked on:** `claude/100004-MOB-zero3-devices` (`fd3929792`, which contains I2C handoff 49 + SPI handoff 50 + `sunxi_ths`). Please land after `claude/100004-MOB-zero3-devices`; if `claude/100005-MOB-0043-poco-c40-wm-touch` (handoff 51) lands first, return this so MOB rebases `sunxi_ths` to handoff 52 per KRN's 0830Z landing-order rule. · **Concerns:** 100004-KRN-0371, 100004-DRV-0147

## What it lands

- **`common/sunxi_ths_nodes.rs`:** single `PROFILES` table binding Zero 3 (`allwinner,sun50i-h616-ths`, 0x05070400) and H5 (`allwinner,sun50i-h5-ths`, 0x01C25000) on their exact tuples; refuses any enabled sharer of the 4 KiB page (GPADC 0x05070000, LRADC 0x05070800, or any neighbour; KRN review condition 1).
- **Masked writes (`NODE_UPDATE`, read first and logged):** Zero 3 CCU +0x9FC (`0x0001_0001`) and syscon +0x000 bit 16 cleared (`0x0001_0000 -> 0`; DE SRAM C is at +0x004 bit 24 and VE SRAM at +0x000 bit 0 per Linux `sunxi_sram.c`, documented in the issue; KRN review condition 3); H5 CCU +0x068 bit 8, +0x074 (`0x8000_0000`), +0x2D0 bit 8.
- **SID calibration:** pure reads with mask 0 on calibration words alone (`+0x214`/`+0x218` on Zero 3, `+0x234` on H5; KRN review condition 2), passed as `sid=`.
- **Boot image `sunxi_ths`:** after `spi_nor`, configurable, handoff 51 on this base (66 images, `BootInfo` 1608 B; syscall ABI unchanged at 46).
- **`tests/sunxi_ths_nodes_host.rs` (5 tests):** both real DTBs (`orangepi-zero3-h618.dtb`, `orangepi-zero-plus2-h5.dtb`), enabled GPADC/LRADC/neighbour refusal, masked writes leaving bit 0 untouched, SID pure-read argument formatting.

## Shown on the Orange Pi Zero 3 (MC-12.1)

Release `202612131930` (`07c58293c54c`, manifest `8f1d985135eb634d`, Effector update `20261213193047.180405834_001437`, slot A confirmed; boot log artifact `20261213193619.571685161_001441-c7212dc3de19de57`, 35,237 bytes, SHA-256 `c7212dc3de19de57b17ba3f693bd39b4ae0618c33180356f455479a74d1f5379`):

```text
[    3.662] init(1) [INIT] sunxi_ths: CCU +0x9FC 0x00000000 -> 0x00010001
[    3.682] init(1) [INIT] sunxi_ths: SYSCON +0x0 0x7FFFFFFF -> 0x7FFEFFFF
[    3.693] init(1) [INIT] STARTED sunxi_ths PID=40
[    4.287] sunxi_ths(40) [SUNXI_THS] THE SID'S FACTORY CALIBRATION WRITTEN: GPU 0x7c2 VE 0x7bc CPU 0x7c1 DDR 0x7cc
[    4.895] sunxi_ths(40) [SUNXI_THS] GPU 44.7 C (0xa8f), VE 44.3 C (0xa93), CPU 44.9 C (0xa8c), DDR 43.0 C (0xaa3)
```

`sunxi_display` lit 1920x1080 unchanged (PHY locked in 203 us), alongside `sunxi_i2c` + `axp_pmic`, `sunxi_spi` + `spi_nor`, Ethernet and Effector; slot A confirmed 16 s after `READY`.

## Tested (LEG9, on `07c58293c` / `e6a576dac`, commits after `07c58293c` are text only)

- Host tests: `sunxi_ths_nodes_host` (5), `sunxi_ths_host` (9), `boot_abi_host` (9), `services_host` (24): all PASS.
- `scripts/ci_local.sh`: `build (aarch64)` (131 s), `aarch64: boot and fault containment` (211 s), `aarch64: programs, shell and four CPUs` (635 s), `aarch64: the board from a device tree, under U-Boot` (119 s): all PASS.
- x86 `bootloader`, `kernel`, and `init` build cleanly; full x86 QEMU groups left to the gate.
