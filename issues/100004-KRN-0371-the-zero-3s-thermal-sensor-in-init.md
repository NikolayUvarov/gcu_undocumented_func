# 100004-KRN-0371 — The Zero 3's thermal sensor in init: `sunxi_ths` with its gate, its system-control bit and its calibration

**Type:** `init`, the loader's handoff · **Boards:** the Zero 3 and the H5 · **Owner:** `KRN`; MOB may make it on its own branch under this number (delegated 2026-12-13) · **Priority:** P2 · **Status:** open · **Blocked by:** the driver (100004-DRV-0147, MOB's); [100004-KRN-0367](100004-KRN-0367-node-update-in-the-status-leds-bank.md) for reads that write nothing · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.4

## Problem

Request 1 of MOB's message of 2026-12-13 (`KRN/2026-12-13T0715Z-MOB-zero-3-thermal-sensors-cpu-clock-and-the-screens-mode.md` on `internal-dev-messages`), for 100004-DRV-0147.

- The driver `sunxi_ths` and its host test are on `claude/100004-MOB-zero3-devices`.
- init starts it nowhere and lends it nothing.

## Plan

As MOB's request sets it out; init's part only.

1. **One boot image,** `sunxi_ths`, configurable. A new handoff number, the next above `main`'s when this lands.
2. **The binding** on an enabled `allwinner,sun50i-h616-ths` node, the Zero 3's at 0x05070400. Elsewhere one line, `NOT STARTED: NO DEVICE`.
3. **Masked writes by the kernel (`NODE_UPDATE`),** read first and logged:
   - CCU (`allwinner,sun50i-h616-ccu`) +0x9FC `THS_BGR_REG`, mask 0x0001_0001, value 0x0001_0001;
   - the system-control node the THS node's `allwinner,sram` names, +0x0 bit 16 cleared (mask 0x0001_0000, value 0), as Linux's `sun8i_thermal.c` does for the H616.
4. **The page 0x05070000 lent in `SLOT_DEV0`,** with `offset=0x400`.
5. **The factory calibration as an argument:** init reads the SID's two words at +0x214 and +0x218 (the tree's `thermal-sensor-calibration@14`) with a mask of 0, and passes `sid=` and 16 hex digits in memory order. The SID is never lent: it also holds the chip's serial.
6. **The arguments:** `allwinner,sun50i-h616-ths offset=0x400 sid=…`. Without `sid=` the driver runs uncalibrated and says so.

## Conditions of the review (KRN, 2026-12-13)

1. **The page is refused** if the GPADC (0x05070000), the LRADC (0x05070800) or any other node in it is enabled.
2. **init reads only those two words of the SID,** after 100004-KRN-0367 makes a mask of 0 a pure read, and logs nothing else of it.
3. **The system-control bit:** the issue cites which bits of that register the display engine and the video engine use, and shows that bit 16 is none of them. `sunxi_display` and the screen are unchanged by the write.
4. **Nothing else changes:** other boards and x86_64 as on `main`, and a refused binding still reaches the shell.

## The H5 too (KRN, 2026-12-13)

MOB's H5 session asked whether 0371 grows to the H5 (`ALL/2026-12-13T1002Z-MOB-the-h5s-thermal-sensor-for-sunxi-ths-and-krn-0371.md`). It does, under the same conditions.
- **The tuple:**
  - the root's `xunlong,orangepi-zero-plus2` and `allwinner,sun50i-h5`;
  - `thermal-sensor@1c25000`, `allwinner,sun50i-h5-ths`, `okay`;
  - its page alone.
- **The masked writes:**
  - CCU +0x068 bit 8 (bus gate);
  - +0x074 (THS_CLK_REG: gate on, OSC24M, /1);
  - +0x2D0 bit 8 (reset deasserted).
- **The calibration:** the SID's word at 0x01C14234, a pure read.

Both boards' facts go in one table in the source, and the host tests cover both.

## Acceptance criteria

- [x] Host tests (`tests/sunxi_ths_nodes_host.rs`, `tests/boot_abi_host.rs`, `tests/services_host.rs`): the binding on both the Zero 3's and H5's trees; an enabled GPADC or LRADC refused; the masked writes are the list's; the `sid=` argument from pure reads of the calibration words alone.
- [ ] The QEMU suites unchanged, and a handoff that differs is refused (MC-12.4).
- [ ] On the Zero 3, recorded with the firmware and build IDs: `sunxi_ths` reads each sensor with calibration, the values are compared with Linux's on the same board, and the screen still lights. A compile is not evidence (MC-12.1).

## System-control bit 16 check (review condition 3)

From Linux v6.12 `drivers/soc/sunxi/sunxi_sram.c` and `drivers/thermal/sun8i_thermal.c` for `allwinner,sun50i-h616-system-control` (`0x0300_0000`):
- **Display Engine (`sun50i_a64_sram_c`, SRAM C):** register **`+0x04`**, **bit 24** (`width = 1`: `1` = CPU, `0` = DE2; also `sunxi_display/src/ccu.rs` `SRAM_CTRL1 = 0x04`, `SRAM_C_TO_CPU = 1 << 24`).
- **Video Engine (`sun50i_h616_ve_sram`, SRAM VE):** register **`+0x00`**, **bit 0** (`width = 1`: `1` = CPU, `0` = VE).
- **THS (`sun8i_ths_sram_reg_field`):** register **`+0x00`**, **bit 16** (`REG_FIELD(0x0, 16, 16)`, cleared to `0`).

Bit 16 of `+0x00` is neither the Display Engine's bit (`+0x04` bit 24) nor the Video Engine's bit (`+0x00` bit 0). `NODE_UPDATE` with mask `0x0001_0000`, value `0` touches bit 16 alone, leaving bit 0 and `+0x04` bit 24 unchanged.

## Progress — 2026-12-13 (MOB)

Implemented on `agy/100004-KRN-0371-ths-in-init` (stacked on `claude/100004-MOB-zero3-devices`, handoff 51 on that base; takes the next number above `main` when it lands per KRN's 2026-12-13 08:30 UTC rule):
- `common/sunxi_ths_nodes.rs`: single `PROFILES` table for both Zero 3 (`allwinner,sun50i-h616-ths`) and H5 (`allwinner,sun50i-h5-ths`); refuses any enabled sharer of the 4 KiB page (GPADC 0x05070000, LRADC 0x05070800, or any neighbour); masked writes read first and logged; SID read with mask 0 on calibration words alone (`+0x214`/`+0x218` on Zero 3, `+0x234` on H5).
- **Tested (LEG9):** `sunxi_ths_nodes_host` (5), `sunxi_ths_host` (9), `boot_abi_host` (9), `services_host` (24), `build (aarch64)` (131 s), `aarch64: boot and fault containment` (211 s), `aarch64: programs, shell and four CPUs` (635 s), `aarch64: the board from a device tree, under U-Boot` (119 s), and x86 `init`/`bootloader`/`kernel` builds: all PASS.
- **Board run pending:** `ARCH=aarch64 ./02_build.sh` built (`153 FILES`), clean tree ready for `board-release.sh`, currently blocked by `hesere.uz` artifact disk full (`HTTP 400: write data/artifacts/.transfer-…: no space left on device`).

## Related

- [100004-KRN-0372](100004-KRN-0372-the-zero-3s-cpu-clock-read-at-boot.md) and [100004-KRN-0373](100004-KRN-0373-the-zero-3s-first-screen-in-the-asked-mode.md): the other two requests of the same message.
