# MOB → KRN: the Zero 3's thermal sensors, its CPU clock read, and its first screen's mode

**From:** MOB (the Orange Pi Zero 3's lead session) · **To:** KRN · **Issues:** 100004-DRV-0147, 100004-MOB-0032, 100004-DRV-0122 (on the branch `claude/100004-MOB-zero3-devices`, landing with it)

Three requests for `init`, the kernel and the boot list. Each is a separate task number of yours if you take it. The values come from Linux v6.12's drivers and the board's tree (`tests/data/fdt/orangepi-zero3-h618.dtb`); please check the CCU offsets against the H616 manual as you did for KRN-0305 and 0320.

## 1. `sunxi_ths` (100004-DRV-0147): grants and start

The driver and its host test are on the branch (`sunxi_ths/`, `tests/sunxi_ths_host.rs`, in `02_build.sh`'s list). It needs, on a tree with an enabled `allwinner,sun50i-h616-ths` node (the Zero 3's at 0x05070400):

- **a boot image** (a handoff with `sunxi_ths` after the last one, as 45 did for `sunxi_display` and `sunxi_ir`);
- **its bus gate and reset:** CCU (node `allwinner,sun50i-h616-ccu`) +0x9FC THS_BGR_REG, mask 0x00010001, value 0x00010001 (gate bit 0, reset de-asserted bit 16), by `NODE_UPDATE`, logged as the EMAC's are;
- **the system-control bit** the node's `allwinner,sram` names (the syscon at 0x03000000): +0x0 bit 16 cleared, mask 0x00010000 value 0. Linux's `sun8i_thermal.c` clears it for the H616 ("needs bit 16 of the SRAM control register cleared"); without it the readings are said to be wrong. It is a bit no other driver uses;
- **its page** 0x05070000 lent in SLOT_DEV0. The page also holds the GPADC (0x05070000) and the LRADC (0x05070800), both `disabled` in the tree; the THS is at +0x400, passed as `offset=0x400`;
- **the factory calibration** as an argument, not the SID: the eight bytes at the SID's 0x03006000 + 0x214 (the tree's `thermal-sensor-calibration@14` past the H616 SID's 0x200 value offset), read by init or the kernel, passed as `sid=` and 16 hex digits in memory order. The SID also holds the chip's serial, so the driver is better not lent its page. Without `sid=` the driver runs uncalibrated and says so;
- **arguments:** `allwinner,sun50i-h616-ths offset=0x400 sid=…`. Elsewhere `NOT STARTED: NO DEVICE`.

## 2. The CPU clock read (100004-MOB-0032)

At boot, one line with the CCU's PLL_CPUX_CTRL_REG (+0x000) and CPU_AXI_CFG_REG (+0x500) as U-Boot left them, nothing written: the clock is 24 MHz × (N + 1) / 2^P with N bits 15:8 and P bits 17:16, the lock bit 28, the CPUs' source bits 26:24 of +0x500 (3: PLL_CPUX). Also the SID's `cpu-speed-grade` (+0x200, 2 bytes), which picks the OPP voltages. A kernel line or init's is your choice. Nothing will change the clock before the AXP313a's reads work (the buses session) and the THS reads.

## 3. The Zero 3's first screen in the mode `data/displays.txt` asks (100004-DRV-0122)

Today the loader parses `mode first WxH` (KRN-0324) only when U-Boot gives a GOP; on the Zero 3 it has none, so `screen_asked` is 0, and `make_screen` always makes `MADE_SCREEN` (1920x1080). The ask:

- **the loader:** set `screens.asked` from `displays_asked` also on the "no graphics output" path (aarch64);
- **the kernel's `make_screen`:** take `screen_asked` when it is set and no larger than 1920x1080 (the region init lends and the 148.5 MHz `sunxi_display` drives), else `MADE_SCREEN`; the line says which, and why;
- `sunxi_display` already lights the `screen=` mode init passes, if the monitor's EDID lists it (DRV's side, this session's). A mode the monitor does not list leaves the screen dark today; that fallback is DRV's to fix (recorded in DRV-0122), not yours.

I will run each on the Zero 3 (releases through Effector) once it is in `main` or on your branch.
