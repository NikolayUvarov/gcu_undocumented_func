# 100005-DRV-0145 — `nvt_ts`: the POCO C40's touch panel (Novatek NT36525B on the JR510's SPI) as a pointer

**Type:** driver · **Owner:** `DRV` (Claude session) · **Priority:** P2 · **Status:** open (2026-12-12: driver, firmware script and host tests written, built for aarch64; not started by init, not run on the phone) · **Blocked by:** init's part and a boot image, and the firmware reaching the driver on the phone ([the slot contract](#the-slot-contract)) · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

MIND Core reaches `MIND>` on the POCO C40 with no input (see [100005-DRV-0144](100005-DRV-0144-poco-c40-keys.md)). This task is the touch panel. A tap and a drag should reach the compositor and `wm` the way a tablet's pointer does.

## What the sources say

From Xiaomi's GPL kernel for frost (`MiCode/Xiaomi_Kernel_OpenSource`, `frost-r-oss`, `47cd8bd80c2c`), MIUI V13.0.17.0.RGFRUXM's `vendor_boot` and the phone. Each is marked with its source.

- **Which panel.** The phone's bootloader passes `panel_cfg=xiaomi C3QP 35 02 0a HD+ video dsi panel` (100005-MOB-0027, the probe's screen). That is `dsi_panel_boe_nt36525b_lv.dts` (`jlq,panel-id <2 0>`), a BOE panel with Novatek's NT36525B, a touch-and-display driver chip (TDDI). The other C3QP panels: BOE NT36525B (`… hd+ longh …`, id 1) and Truly FT8006SAA (FocalTech, ids 3 and 4).
- **Its touch node** (same file, `&ssi1`): `compatible = "novatek,NVT-ts-spi"`, `reg = <0>`, `novatek,reset-gpio = <&gpio 8 0>`, `novatek,irq-gpio = <&gpio 9 0>`, `novatek,swrst-n8-addr = <0x03F0FE>`, `novatek,spi-rd-fast-addr = <0x03F310>`, 720 × 1650, `spi-max-frequency = <10000000>`. The driver does not drive the reset pin (`NVT_TOUCH_SUPPORT_HW_RST 0`): the panel's reset is the display's.
- **The bus** is SPI controller `ssi1`, `jlq,jlq-spi`, at 0x34102000 with `ap_ctrl` 0x34103010 (`jr510_ssi.dtsi`), SPI 56. Its select is **GPIO 65** (`jr510_c3qp_common.dtsi`: `cs-gpios = <&gpio 65 0>`; `cs_state`), and pin `SSI1SSN` is muxed to GPIO. Its clocks: `ssi1_clk` is top_crg (0x34511000) +0x188, gate bit 0 (write-enable 16) and a divider of `pll_comm` (800 MHz) in bits 4:1 (write-enable 20:17), 9 to 15. `ssi1_pclk` is CM4 sysctrl (0x34103000) +0xC bit 3 (`jr510_clock.dtsi`, `clk-jr510.c`). The protocol select `ap_ctrl` gets bit 0 set (Motorola SPI) (`spi-jlq.c`).
- **The controller** (`spi-jlq.{c,h}`): a Synopsys SSI. CTRL0 0x00, CTRL1 0x04, EN 0x08, SE 0x10, BAUD 0x14 (even, ≥ 2), STS 0x28 (BUSY 0, TFNF 1, RFNE 3), IE 0x2C, DMAC 0x4C, DATA 0x60. The PIO path shifts one byte in and one out at a time, with the GPIO select low for the whole transfer.
- **The GPIO block** at 0x3450D000 (`jlq,jr510-gpio`; its pinctrl at 0x34501000): DR 0x00 + 4·(n/16), DDR 0x40 + 4·(n/16), each with a write-enable mask in bits 31:16; the input port at 0x80 + 4·(n/32). Pin mux at pinctrl + 4·pin: mux bits 1:0, pull bits 9:8 (1 up). Pins: SSI1TX 54, SSI1RX 55, SSI1CLK 56 (`ssi1` is mux 0), SSI1SSN 57 (GPIO 65 is mux 3), GPIO9 9 (mux 0) (`pinctrl-data-jr510.c`, `pinctrl-jlq.h`, `jlq-ap-gpio.c`).
- **The chip's protocol** (`nt36xxx.c`). A page command is `FF, addr[22:15], addr[14:7]`. A write is `0x80 | addr[6:0]` followed by data. A read is `addr[6:0]` and a dummy byte, then data. The chip is told apart by six trim-ID bytes at 0x3F004 (or 0x1F64E), after a boot loader reset (0x69 to SWRST_N8, then SPI_RD_FAST off). A trim ID `xx FF FF 25 65 03` with `xx` 0x0B or 0x0C is the NT36672A's memory map, which has hardware CRC (`nt36xxx_mem_map.h`). Which ID this phone's chip has is not known until it is read.
- **The chip keeps no firmware**. The frost driver writes `novatek_ts_fw_lv.bin` into its SRAM 14 s after boot and after every watchdog report (`BOOT_UPDATE_FIRMWARE`, `nt36xxx_fw_update.c`). The steps: a boot loader reset; the ILM/DLM CRC banks; every partition of the file's header; the boot loader's CRC on; the firmware CRC asked (0xAE); BOOT_RDY; reset state 0xA0 polled. The file is in `vendor_boot`'s ramdisk, `system/etc/firmware/` (read from MIUI V13.0.17.0.RGFRUXM, 2026-12-12): `novatek_ts_fw_lv.bin`, 118784 bytes, SHA-256 `7eee0b71…b08e`; version 0x16; 19 partitions; 0x1B000 bytes to write. The stock `novatek.ko` in that ramdisk names the same file.
- **A report** is the event buffer's first 65 bytes. It has ten slots of six bytes: ID in bits 7:3, state 1 or 2 for a finger down; X = b1 << 4 | b3 >> 4; Y = b2 << 4 | b3 & 0xF; width; pressure. A checksum at 64. 0x77 × 6 means an ESD handshake; 0xFD/0xFE × 6 means the watchdog.

## The driver

`nvt_ts/` (ring 3, `no_std`):

- `src/ssi.rs`: the controller and the GPIO select. It sets up mode 0, 8 bits, transmit-and-receive and BAUD = input ÷ 10 MHz (even). It reads back BAUD and CTRL0: all zeros means unclocked. The select is made an output, high, and its read-back is checked. A transfer holds the select low, shifts each byte out and its answer in, waits for not-busy and lets the select go. A stall names the byte. Each GPIO write names only its own pin.
- `src/nvt.rs`: the protocol: page, write, read, the engineering reset (0x5A to 0x7FFF80), the boot loader reset, the trim-ID table of `nt36xxx_mem_map.h` (in its order) and the maps it uses, the reset state, the firmware's information, and both download paths (`_hw_crc` and the checked one), three tries each.
- `src/fw.rs`: the firmware file. It finds the end flag `NVT`/`MOD`, checks the version and its complement, and reads the partitions: ILM, DLM, the info sections, the header, the overlays. It keeps the stock driver's quirk of reusing the last position past the header. For a chip without hardware CRC it computes the checksums.
- `src/report.rs`: the report parser (checksum, ESD, watchdog, fingers past the panel dropped, pressure's high bytes) and the pointer. The pointer follows the first finger down (the lowest ID). It is sent as an absolute pointer event with the left button held (`pointer_absolute`, 0–4095 of the screen, as the QEMU tablet's and USB tablets' are) and released where the finger lifted. The compositor and `wm` take it as they take a tablet's.
- `src/args.rs`: init's arguments and the two pinned firmware files.
- `src/main.rs`: the order is the stock driver's. Engineering reset, 10 ms, identify, then the firmware, from SLOT_MEM if init lent it as memory, else `data/firmware/novatek/` through SLOT_VFS, checked by size and SHA-256. Then the download, the information, and a poll of the event buffer every 10 ms (no interrupt). After 10 watchdog reports in a row the firmware is written again. Log lines: the SPI rate, the interrupt line's level, the chip and its trim ID, the firmware's version and partitions, the time to start it, the first touch.
- **The firmware is proprietary** (Xiaomi's and Novatek's, AGENTS.md section 3). [`scripts/firmware/nt36525b.py`](../scripts/firmware/nt36525b.py) (called by `scripts/proprietary.sh fetch`) reads `vendor_boot` from MIUI V13.0.17.0.RGFRUXM's OTA on `cdnorg.d.miui.com` by HTTP ranges (about 40 MB of 2.6 GB). It checks it against the payload's manifest and a pinned SHA-256, unpacks the LZ4 ramdisk and the cpio, and checks each file's SHA-256. With `--vendor-boot` it reads the fastboot package's `vendor_boot.img` instead. The files go to ignored `proprietary/firmware/novatek/`, then to a disk's `data/firmware/novatek/` with `copy`. They are never committed and never in an image. Both routes were run on 2026-12-12 and gave the pinned files (the OTA in 86 s).

## The slot contract

What init gives `nvt_ts`, for MOB's platform agent to write into init and U-Boot's tree for this board and ask KRN to delegate:

**Nodes the tree must have** (U-Boot's `jr510-frost.dts` has none of them yet; MOB's), each `status = "okay"` and with registers, so that the kernel lists them:

| Node (compatible) | reg | Why |
|---|---|---|
| `jlq,jlq-spi` (ssi1) | `<0 0x34102000 0 0x1000>` | lent to the driver |
| `jlq,jr510-gpio` | `<0 0x3450D000 0 0x1000>` | lent to the driver (only this range: the pinctrl page must be a node of its own, since NODE_UPDATE writes a node's first range and refuses a range lent) |
| a pinctrl node, e.g. `jlq,jr510-pinctrl` | `<0 0x34501000 0 0x1000>` | init's pin writes |
| `jlq,top_crg_clks` | `<0 0x34511000 0 0x1000>` | init's clock write |
| `jlq,cm4_sysctrl_clks` | `<0 0x34103000 0 0x1000>` | init's clock and protocol writes |
| the panel, `novatek,NVT-ts-spi`, a child of ssi1 (`reg = <0>`, the frost properties) | — | tells init the board has the panel (a SPI child; not a CPU-bus node) |

**Init's writes before the start** (`platform::node_update`, each read back and logged by the kernel):

| Node | Offset | Mask | Value | What |
|---|---|---|---|---|
| top_crg | 0x188 | 0x001F_001F | 0x001F_0013 | `ssi1_clk`: gate on, divider 9: 800 MHz ÷ 10 = 80 MHz |
| cm4 sysctrl | 0x00C | 0x0000_0008 | 0x0000_0008 | `ssi1_pclk` on |
| cm4 sysctrl | 0x010 | 0x0000_0001 | 0x0000_0001 | ssi1 as Motorola SPI (`ap_ctrl`) |
| pinctrl | 0x0D8 (pin 54, SSI1TX) | 0x303 | 0x100 | `ssi1`, pull-up |
| pinctrl | 0x0DC (pin 55, SSI1RX) | 0x303 | 0x000 | `ssi1` |
| pinctrl | 0x0E0 (pin 56, SSI1CLK) | 0x303 | 0x000 | `ssi1` |
| pinctrl | 0x0E4 (pin 57, SSI1SSN) | 0x303 | 0x103 | GPIO 65 (the select), pull-up |
| pinctrl | 0x024 (pin 9, GPIO9) | 0x303 | 0x000 | GPIO 9 (the panel's interrupt) |

The argument `clock=` is computed from top_crg +0x188's read-back: 800 MHz ÷ (((v >> 1) & 0xF) + 1) when bit 0 is set. With the gate off, the driver is not started.

**Grants:**

| Slot | Value |
|---|---|
| Image | a new boot image `nvt_ts` (BOOT_SERVICES / BOOT_FILES, a handoff: KRN's) |
| SLOT_DEV0 | `PLATFORM_MMIO(ssi1 node, 0)`: 0x34102000, one page |
| SLOT_DEV1 | `PLATFORM_MMIO(gpio node, 0)`: 0x3450D000, one page. This is lent whole: the driver could drive any of the 128 GPIOs, though each of its writes names one pin. That is the cost of MC-3.1 here, as `sunxi_ir`'s page shared with R_PIO is |
| SLOT_MEM | the firmware `novatek_ts_fw_lv.bin` as a memory object, read-only, at least 118784 bytes. On the phone MIND has no storage driver for the card yet ([100005-MOB-0027](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/100005-MOB-0027-poco-c40-first-light/issues/100005-MOB-0027-poco-c40-first-light.md), "Not yet"), so `data/firmware/` cannot be read there. A way: U-Boot's boot script `fatload`s `data/firmware/novatek/novatek_ts_fw_lv.bin` from `mmc 0:1` into a range it reserves, names it in the OS tree (a node with `reg`, e.g. `mind,firmware-blob` with `mind,name = "novatek_ts_fw_lv.bin"`, kept out of the EFI memory map as reserved), and init lends that node's range here. `PLATFORM_MMIO` refuses RAM today, so KRN must say whether such a no-map reserved range is lent that way or through a kind of its own |
| SLOT_VFS | otherwise, once a storage driver reads the card: a `vfs_server` client badged `BADGE_READER`, as `bcm_fmac`'s |
| SLOT_PRIV | `PLATFORM_PRIVILEGE(CAP_KIND_INPUT)` |
| IRQ, DMA | none: polled every 10 ms. GIC SPI 58 is the whole GPIO block's line, and SPI 56 ssi1's: neither is needed |
| Arguments | `novatek,NVT-ts-spi clock=<Hz> spi-hz=10000000 cs=65 irq=9 width=720 height=1650 swrst=0x3F0FE rd-fast=0x3F310 firmware=lv` (all but `clock=` default to these values) |
| Order | after the compositor; the display must be lit (the bootloader's); not essential |

**Risk to check on the first run.** ssi1 sits in the CM4 sensor-hub's block (0x341xxxxx; the stock tree's `nanohub` names it). If that block's bus is not powered while Android's kernel is absent, its registers read zero and the driver says "ITS CLOCKS ARE GATED". The next step would then be the block's power, which nothing here covers.

## Tests

- `tests/nvt_ts_host.rs` (19 tests). It models the SSI (a byte shifted only while enabled and with the select low), the GPIO block's write-enable masks, and a Novatek chip that keeps the page, writes, answers reads after the dummy byte, resets into its boot loader and boots. At boot, the model checks every partition's bytes in SRAM, the boot loader's CRC bit and the 0xAE command. It writes its reset state and information. It can also fail to boot, or carry the checksums of a chip without hardware CRC. Covered: the constants; the divider; the start and its unclocked case; the select and a stall; page/read/write framing; the trim table's order; identification and an unknown chip; a synthesized firmware file in the frost layout and a broken one; both download paths and their retries; the reports; the pointer; the event words; the arguments. When `proprietary/firmware/novatek/novatek_ts_fw_lv.bin` is present, the real file's header is parsed too: version 0x16, 19 partitions, 0x1B000 bytes, the header at index 14. This was checked here on 2026-12-12; without the file the test checks nothing.
- Built for `aarch64-unknown-none-softfloat` and `x86_64-unknown-none`, without warnings (`cargo build --release`, in the crate). The crate is not in `02_build.sh`'s `USER_CRATES` yet: the aarch64 root holds 128 ELF files on `main`, the loader's `list` gives the first 128, and two more programs pushed `uptime` out of the shell's list (the aarch64 groups failed so on 2026-12-12) until the shell takes the paged list (000-KRN-0339, APP's 000-APP-0250). It goes there with the boot image KRN adds.
- Evidence holds for the models only (MC-12.1). The phone's chip, its trim ID and whether its SPI block is clocked are unknown until it runs.

## Acceptance criteria

- [x] The controller and bus found in the frost tree and kernel: NT36525B on ssi1, select GPIO 65, interrupt GPIO 9, pins and clocks.
- [x] A ring-3 driver: the JLQ SPI controller, Novatek's protocol, its firmware download and reports, the first finger as an absolute pointer through the input privilege.
- [x] The proprietary firmware: fetched from a named source by a script into `proprietary/`, checked by SHA-256, never committed.
- [x] Host tests on register models; aarch64 build; the slot contract written down.
- [ ] init starts it on the phone with the contract's nodes, writes and grants, and the firmware reaches it (KRN and MOB).
- [ ] On the phone: the chip identified, its firmware started, a touch moving the pointer and a tap clicking in `wm`.

## Progress (2026-12-12)

Written, tested on the models and built; branch `claude/100005-DRV-0144-poco-c40-input`. Not run on the phone, for the same reasons as 100005-DRV-0144.

**Local CI on LEG9** (2026-12-12, this branch at `8639bcf7a`, not a gate): `build (x86)` PASS, `host tests` PASS (both new tests in the run), `build (aarch64)` PASS, `aarch64: programs, shell and four CPUs` PASS, `aarch64: tools` PASS (at `0472b8c8b`; the drivers' crates are not in the image either way), `aarch64: the board from a device tree, under U-Boot` PASS. These are QEMU and host results; they say nothing of the phone (MC-12.1).

## Related

- [100005-DRV-0144](100005-DRV-0144-poco-c40-keys.md): the keys.
- 100005-MOB-0027: MIND on the phone; its U-Boot and tree.
- `usb_hid` (`libmind/src/hid.rs`) and `virtio_input`: absolute pointers the same way.

## Progress (2026-12-13): started by init on the phone; the firmware through SLOT_FILE

Made by MOB for 100005-MOB-0043 (init's part under 100005-KRN-0361).
- **The bus is U-Boot's to open**, not init's writes: `mind_touch` (U-Boot, `tools/jr510_uboot/files/board/jlq/jr510/mind_touch.c`) opens ssi1's clocks and pins and checks them, then marks ssi1 (with `clock-frequency`) and the GPIO block `okay` in the OS's tree; init lends the two pages and writes nothing. The table "Init's writes before the start" above is replaced by that.
- **Read over the bus from U-Boot on the phone** (2026-12-13 13:47 and 14:44 UTC): trim ID `0b 00 00 25 65 03` (the NT36672A's map in `nvt.rs`'s table), the interrupt line low, 100 reads of 14 bytes in 3.5 ms (the bus at 10 MHz, its input 80 MHz).
- **A slot clash fixed:** `SLOT_VFS` is `SLOT_DEV1` (3), so the reader init lent there replaced the GPIO page, and the driver said `NO SPI CONTROLLER IN SLOT_DEV0 OR NO GPIO BLOCK IN SLOT_DEV1` (run mob43-touch4, 14:55 UTC). The firmware now comes through `SLOT_FILE`: a read-only scope of `data/firmware/novatek/` alone (`scopes_of`), which the driver uses with `mind::fs::use_scope`.
