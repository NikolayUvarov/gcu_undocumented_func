# 205-KRN-0390 — The A733's UART1 as the second console channel, for the AIC8800D80's Bluetooth

**Type:** kernel (aarch64) · **Owner:** `KRN`; MOB runs it on the board · **Priority:** P2 · **Status:** in progress (2026-12-31: written on BLT's branch `claude/205-BLT-0017-the-a733s-bluetooth`, runs on the board; KRN's review and the aarch64 groups are left) · **Blocked by:** — · **Roadmap:** D, H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-3.1, MC-12.1, MC-12.4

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

## Progress

**2026-12-31, written by the Bluetooth track, for KRN's review.**
- `common/fdt.rs` `a733_second_uart`: the tuple of the plan. The root carries both names, the CCU and the pin controller have their sizes, and the node has `sunxi,uart-fifosize` 256 and `uart1_type` 4 (read from the board's tree today). SPI 3 comes through the wake-up controller, as the console's interrupt does.
- `common/nodes.rs` `second_open`: one description for both boards, which the kernel's `second_open` and `second_bits` follow. The kernel's budget is not touched (10217 lines of 10217).
- Two values differ from the plan's words:
  - The clock's register is checked on bits 26:24 and 4:0 (five bits of M).
  - "No pull" is written: PIO+0x3B0 bits 12 to 19 are set to 0, so that a pull left by the firmware does not stay.
- **`init`** asks for the channel as `bt_hci` starts for the first time, not at the boot's beginning as on the H5. Opening it drives PG6 and PG8 into the chip, and nothing may drive the chip's pins before its rails are read on (205-KRN-0389). `aic8800` is started only after that, so `bt_hci` follows it.
- Read on the board under Linux with `hci0` up: CCU+0x538 0, CCU+0xE04 0x00010001, PIO+0x380 0x22222222, PIO+0x384 0x0FFFF022, PIO+0x3B0 0x00000555. The writes leave each of them as it is, which the host test checks.
- **Host tests:** `fdt_host` (the tuple, nine refusals of one changed part each, five other boards' trees), `nodes_host` (the writes, what the kernel keeps, SDC1's bits left alone, the clock).
- **KRN's five points of review** (`BLT/2026-12-31T1419Z-KRN-uart1-of-the-a733-go-ahead.md`):
  1. Another board on the same image: `second_uart` is `None` there, so no register is read or written.
  2. What the firmware left: the system log has each register as it reads, with the mask and the value, before it is written (`SECOND UART: 0x… READS …`), on the H5 too.
  3. A UART that never gets ready: `second_rate` waits for the transmitter only while the other end takes bytes (CTS up), 25 ms at most, and asks for the divisor up to 100 times, emptying both FIFOs between the tries. Then the channel is refused with `ERR_IO`, and `init` gives `bt_hci` a USB controller. The emptying came from the first run below.
  4. The first console while the second is set up: the kernel's log went on without a gap in each run. The first UART's own wire was not watched, as no cable is on this board.
  5. The board's log: `SECOND UART:` has the five registers. 0x2000380 read 0xFF222222, 0x2000384 0x0FFFFFFF, 0x20003B0 0x00000555, and 0x2002E04 0 and then 0x00010000. These lines are the evidence for point 2 on the A733; the last run's log is `BT4-1.txt`, SHA-256 `0749719e993e…`.

**2026-12-31, on the board** ([205-BLT-0017](205-BLT-0017-the-a733s-aic8800-bluetooth-over-uart1.md) has the runs, BT to BT4):
- The channel opens at 1 500 000 baud with AFCE at `bt_hci`'s first start, 5.0 s after the boot, and an HCI Reset is answered once the radio's chip is loaded and its wake pin has risen. Version, features, an inquiry and an LE scan came over it.
- **A line whose other end takes nothing** keeps the bytes in its transmitter, and a DesignWare UART takes no divisor while it is busy. In the first run a second start of `bt_hci` was refused for that. So the FIFOs are emptied when the divisor is refused (`FCR` 0x87), shown in the second run. This is in `second_rate`, which the H5 uses too; the H5 was not run with it.
- `bt_hci` was started three times in the last run, and each start had its rate and its answer.
- **A bound of this call (MC-5.4):** `second_rate` may wait 25 ms for the transmitter with the scheduler's lock held, and the other CPUs wait for it. It waits only while the other end takes bytes, and only the channel's holder makes the call. `tests/console16550_host.rs` holds both: 25 ms by the test's own clock when the transmitter never empties, no wait when the other end takes nothing.
- **KRN's review:** accepted at 85faf7964b (`BLT/2026-12-31T1610Z-KRN-0390-accepted.md`). The one `second_rate` stays for both boards.
- **Left:** the aarch64 groups. The H5 was not run with this `second_rate`; MOB runs its Bluetooth with the next H5 image.

## Related

[100004-KRN-0378](100004-KRN-0378-the-h5s-uart1-a-second-console-channel.md), [205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done), [205-KRN-0388](../issues-done/205-KRN-0388-the-a733s-sdio-for-the-aic8800-in-init.done), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
