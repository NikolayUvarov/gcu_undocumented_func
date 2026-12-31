# 205-KRN-0390 — The A733's UART1 as the second console channel, for the AIC8800D80's Bluetooth

**Type:** kernel (aarch64) · **Owner:** `KRN`; MOB runs it on the board · **Priority:** P2 · **Status:** open · **Blocked by:** [100004-KRN-0378](100004-KRN-0378-the-h5s-uart1-a-second-console-channel.md) in `main` · **Roadmap:** D, H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-3.1, MC-12.1, MC-12.4

## Problem

MOB's request (`KRN/2026-12-16T0450Z-MOB-a733-uart1-as-a-second-channel-for-bluetooth.md`, corrected at 0453Z).
- The Orange Pi 4 Pro's Bluetooth is the AIC8800D80's, on UART1. Linux runs it at 1 500 000 baud with flow control.
- 100004-KRN-0378 gives the H5 a second console channel: the kernel opens the UART, keeps a 4 KiB ring, and the channel's holder sets the rate. The same shape is asked on the A733's exact tuple.

## Plan

The values are from MOB's request: the vendor tree (linux-orangepi 3de7a14a) and the board's saved tree.

1. **The tuple** in `common/fdt.rs`:
   - `uart@2501000`, `allwinner,uart-v100`, 0x02501000 + 0x400, SPI 3, four lines;
   - FIFO 256 (`sunxi,uart-fifosize` 0x100);
   - on the root `xunlong,orangepi-4-pro` / `arm,sun60iw2p1` only;
   - the CCU `allwinner,sun60iw2-ccu` at 0x02002000.
2. **The clock.** CCU+0x538 must read 24 MHz undivided (mux 26:24 = 0, M 4:0 = 0), or the channel is refused, as 0378 refuses the H5's APB2. 1 500 000 baud is divisor 1.
3. **Gate, reset and pins.**
   - UART1's gate and reset are CCU+0xE04 bits 0 and 16.
   - PG6..PG9 go to function 2, changing only PIO+0x380 bits 24–31 and PIO+0x384 bits 0–7. PG0..PG5 are SDC1's ([205-KRN-0388](../issues-done/205-KRN-0388-the-a733s-sdio-for-the-aic8800-in-init.done)).
   - No pull, as Linux has it.
4. **Flow control.** AFCE (MCR 0x22) as 0378. The transmit room counts the 256-byte FIFO.
5. **The holder.** As 0378: init asks for `PLATFORM_CONSOLE` 1 once, and gives it to Bluetooth's transport once BLT's service exists. Bluetooth makes sense only after the chip's patches went in over SDIO (205-DRV-0141).

## Acceptance criteria

- Host tests: the tuple and its refusals; the masked writes touch only their bytes.
- QEMU: no change (no such tuple on `virt`). The aarch64 groups pass.
- On the board: the channel opened at 1 500 000 with AFCE, and an HCI Reset answered after the Wi-Fi firmware load. Recorded by MOB with the build.

## Related

[100004-KRN-0378](100004-KRN-0378-the-h5s-uart1-a-second-console-channel.md), [205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done), [205-KRN-0388](../issues-done/205-KRN-0388-the-a733s-sdio-for-the-aic8800-in-init.done), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
