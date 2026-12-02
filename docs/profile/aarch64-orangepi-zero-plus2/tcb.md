# Trusted computing base — `aarch64/OrangePi-ZeroPlus2-0` (a skeleton, not tested)

What each guarantee would rest on when MIND Core runs on the Orange Pi Zero Plus 2 H5. Read in the code and in the firmware's sources; **none of it has run on the board** (MC-12.3). The kernel, its architecture layer and the services are those of [`aarch64/QEMU-virt-0`'s TCB](../aarch64/tcb.md); this page says what the board puts in their place or beside them.

| Guarantee | TCB on this board | Status |
|---|---|---|
| Every guarantee | **The firmware:** the H5's boot ROM; U-Boot's SPL, which sets up the DRAM; TF-A's BL31, which stays resident at EL3 as PSCI and the secure monitor; U-Boot and its UEFI until `ExitBootServices`. None is checked by our keys; U-Boot and TF-A are built from the pinned sources of `scripts/boards.toml` by `scripts/board_uboot.sh` | not tested |
| Memory isolation between tasks; kernel integrity | The CPU (MMU, exception levels); the EL2 state the kernel leaves (100004-PRT-0014); the bootloader and the kernel. `usb_host`, whose EHCI and OHCI do DMA (HCI0; HCI2 and HCI3 with the expansion board, 100004-MOB-0019), is in this TCB, as the H5 has no IOMMU (MC-1.5); `audio_gw`, to which `init` lends the DMA engine's page (100004-DRV-0123, 100004-KRN-0316), joins it once the codec's node is enabled; so does `sunxi_display`, which writes the DE2 layer's address the DE scans from (100004-KRN-0319); `sunxi_mmc` moves its data through the FIFO by the CPU | not tested |
| CPU start, reset and power off | PSCI as TF-A's BL31 implements it, by SMC | not tested |
| Interrupt delivery | The GIC-400 (GICv2) without a GICv2m frame | not tested |
| The board's layout | U-Boot's device tree, believed for where each device is; the kernel's reader (`common/fdt.rs`, `arch/aarch64/devicetree.rs`) | host tests of Linux's tree only |
| The `PL` port's pins | `sunxi_ir`, which holds R_PIO's registers in the CIR's page (100004-KRN-0317): it could change any `PL` pin's function, pull or level. Only with the CIR's node enabled | not tested |
| The console | The kernel's 16550 code and its byte channel (100000-KRN-0222): UART1 shares UART0's page, so no task gets the UART's registers; the shell holds the channel | host tests only (100000-PRT-0010) |
| A frozen machine restarts | The A31's watchdog and the kernel's feeding of it (100004-PRT-0015) | not tested |
| Calendar time | The H5's RTC counters and `rtc`'s Allwinner part (`rtc/src/sunxi.rs`), once `init` starts it for the node, or `rtc`'s clock in memory and the monotonic counter (`rtc/src/memory.rs`) if `init` starts it with no device; what sets them, `timed` and its servers ([clocks.md](../clocks.md)) or the shell's `date set`; until a set after power came, no time at all | host tests only (`tests/sunxi_rtc_host.rs`); not started by `init` |
| The device key; TLS | The kernel's generator and the loader's seed from the card's seed file (100000-KRN-0279), with the card's secrecy; not run on the board | `kernel/src/random.rs`, `common/chacha20.rs`, `common/seed.rs`, the loader |
| The bench's components | *to be named* (README, "The bench's components") | — |
