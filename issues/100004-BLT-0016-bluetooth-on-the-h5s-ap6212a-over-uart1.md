# 100004-BLT-0016 — Bluetooth on the H5's AP6212A over UART1

**Type:** library (`bt_host`), driver (`bt_hci`) · **Owner:** `BLT` · **Priority:** P2 · **Status:** open (2026-12-13: the UART transport and the Broadcom bring-up host-tested on `claude/100004-BLT-0016-h4-uart`; nothing run on the board) · **Blocked by:** KRN: the console channel extended to UART1, the second 16550 in the console's page (the shape KRN accepted under 100004-KRN-0370, "a number when a module needs it": asked now); BT_REG_ON, the pin that powers the module's Bluetooth part, not confirmed (see below) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H / 100004, [700](700-bluetooth.md) · **Constitution:** MC-1.5, MC-3.1, MC-6.1, MC-12.1, MC-12.3

## Problem

The Orange Pi Zero Plus 2 (H5) carries an AP6212A: a Broadcom BCM43430A1 whose Wi-Fi is on mmc1's SDIO (`bcm_fmac`,
100004-MOB-0015) and whose Bluetooth is on a UART. `bt_hci` knows only a controller that `usb_host` hands it.

- **The line.** UART1, a DesignWare 16550 (`snps,dw-apb-uart`) at 0x01C28400, `reg-shift` 2, `reg-io-width` 4, GIC SPI 1;
  pins PG6 TX, PG7 RX, PG8 RTS, PG9 CTS, function 2; its bus gate is `BUS_CLK_GATING_REG3` (CCU + 0x06C) bit 17, its
  reset `BUS_SOFT_RST_REG4` (CCU + 0x2D8) bit 17; its clock APB2, 24 MHz. In Linux v6.12's tree
  (`tests/data/fdt/orangepi-zero-plus2-h5.dtb`) the node is `okay` with both pin groups and no `bluetooth` child.
- **Its page.** UART0, the kernel's console, is at 0x01C28000: both, with UART2 and UART3, share one page. A ring-3
  driver can never hold UART1's registers without the console's (MC-3.1, MC-1.5). KRN accepted the shape: the kernel's
  console channel (PLATFORM_CONSOLE, CAP_KIND_CONSOLE, TEXT_READ and TEXT_WRITE; ABI 29, 100000-KRN-0222) extended to a
  second 16550 in the console's page, lent to one driver as the console's channel is to `uart_serial`.
- **Its power.** The module's BT_REG_ON is not known for this board. A 2018 LKML review of the H3 Zero Plus 2's tree
  proposed shutdown PA10, device-wake PL2 and host-wake PA20, and the reviewer doubted them; the H5's tree has no
  Bluetooth node; U-Boot's preboot sets only PA9, WL_REG_ON (`scripts/boards.toml`, 100004-MOB-0017). If BT_REG_ON is
  low, the controller answers nothing whatever the transport does.
- **Its firmware.** The BCM43430A1's ROM answers HCI as it is; Linux loads `BCM43430A1.hcd` (patchram) before use.
  Whether the ROM alone scans is not known.

## Plan

1. **The transport, host-tested (done on the branch, commit 1).** `bt_host::h4`: framing of command (0x01) and ACL
   (0x02) packets, and a deframer of the controller's byte stream into events (0x04) and ACL packets that survives
   packets split across reads and several in one read, and finds its place again by stated rules: a byte between
   packets that starts none is skipped; a header that cannot be a controller's (event code 0, a Command Complete
   shorter than 3, a Command Status not of 4, an ACL handle above 0x0EFF, a boundary flag 0b00 or 0b11, broadcast
   0b11, a length past 2048) is rejected and the scan goes on from the byte after its indicator; a packet begun whose
   next byte is 200 ms late is dropped; what the line held before the bring-up's first poll is dropped whole.
   `bt_host::uart::H4` turns a byte channel (`Channel`: write, read without waiting, the time, a wait, the log, the
   firmware) into `driver::Port`, events and ACL packets in queues of their own, so `driver`'s bring-up and loop run
   unchanged.
2. **The Broadcom bring-up without firmware (done on the branch, commit 1).** `driver::Bring::up` on manufacturer 15:
   HCI Reset, Read Local Version Information decoded (HCI and LMP versions with their Core names, the manufacturer,
   the chip by its LMP subversion as Linux's btbcm names it, 0x2209 = BCM43430A1, and the firmware's
   major.minor.build), Read Local Name (a controller that does not answer it is still brought up), Read BD_ADDR. The
   log on a BCM43430A1's ROM, as the scripted controller of the tests answers:
   ```
   [BT] VERSION: HCI 7 REVISION 0000, LMP 7 SUBVERSION 2209, MANUFACTURER 000F (CORE 4.1, BROADCOM)
   [BT] BROADCOM BCM43430A1 (001.002.009) BUILD 0000: ITS ROM'S FIRMWARE, NO PATCHRAM LOADED
   [BT] LOCAL NAME "BCM43430A1"
   [BT] ADDRESS 2C:41:7D:B7:29:43
   ```
   The real controller's numbers are the board's to show.
3. **`bt_hci` over the channel (done on the branch, commit 2).** Started with the word `uart` and a CAP_KIND_CONSOLE
   capability in `SLOT_DEV0`, `bt_hci` runs the driver over `H4` on that channel (TEXT_WRITE; TEXT_READ with
   TEXT_NOWAIT, ERR_BUSY taken as no bytes, 0 as the channel's end), then the same quiet or active path as over USB
   (ACL data on the UART). With the word but no channel it says so and takes the USB path; without the word, the USB
   path is unchanged. Built for x86-64 and aarch64 with no warnings.
4. **KRN's part (asked, not made here).** The channel to UART1 must give:
   - a second CAP_KIND_CONSOLE-like handle, for UART1 alone, that `init` grants `bt_hci` in `SLOT_DEV0` with the
     argument `uart` (H5 only, by exact tuple: the node at 0x01C28400, `okay`, compatible `snps,dw-apb-uart`);
   - bytes out (TEXT_WRITE) and bytes in from a ring the kernel fills from the RX FIFO (TEXT_READ, TEXT_NOWAIT), with
     its overruns counted;
   - the rate set by the holder: divisor = 24 MHz / (16 × rate), so 115200 is divisor 13 (115385, +0.16 %) and
     1 500 000 is divisor 1; 115200 at start, the controller's default;
   - RTS/CTS hardware flow control, the DW UART's MCR AFCE (bit 5) with RTS (bit 1), so a slow drain of the RX FIFO
     stops the controller rather than losing bytes;
   - `init`'s CCU and pin writes: the gate and reset bits above, PG6–PG9 to function 2.

   The request draft names the exact registers.
5. **BT_REG_ON.** Find the pin: the board's schematic (Orange Pi Zero Plus 2 v1.x), or a measurement. Then either
   U-Boot's preboot sets it high next to PA9 (`preboot-high` in `scripts/boards.toml`, MOB's), or, if it is on port A
   (PA10 is the proposal), the one-pin grant of 100004-KRN-0369 lets a driver raise it, since port A is the status
   LED's bank.
6. **Hooks left for later, documented in `bt_host/src/bcm.rs`:**
   - **patchram:** Download_Minidriver (0xFC2E), a wait of ~50 ms, each record of `BCM43430A1.hcd` sent as the command
     it is (Write_RAM, 0xFC4C), Launch_RAM (0xFC4E), a wait of ~250 ms, HCI Reset, the version read again. The file is
     proprietary: a script fetches it into `proprietary/` by SHA-256 from a named source and the image script copies
     it to `data/firmware/` (AGENTS.md, section 3); `driver::Firmware` gains its variant then;
   - **the rate:** Update_UART_Baud_Rate (0xFC18) to 1 500 000, then the UART's divisor changed through KRN's
     channel.

## Acceptance criteria

- [x] H4 framing and the deframer host-tested: every read size from one byte to the whole stream, packets cut
  anywhere, noise between packets, rejected headers with the scan going on inside them, a stalled packet
  (`tests/bt_h4_host.rs`).
- [x] The bring-up over a byte pipe against a scripted BCM43430A1: reads of one byte, mixed sizes and all at once, a
  vendor event before each answer, noise and a false indicator before each answer, half a packet on the line before
  the bring-up, a controller that does not give its name, the quiet path after it; events and ACL packets in one
  read given each to its own poll.
- [x] `bt_hci` takes the byte channel when its argument says so; the USB path unchanged; built for aarch64 and
  x86-64 with no warnings.
- [ ] On the H5 (needs KRN's channel and BT_REG_ON high): HCI Reset answered and Read Local Version logged.
- [ ] Bonus: a listening round (inquiry and LE scan) on the ROM's firmware, or after the patchram.

## Progress

- 2026-12-13: commit 1, `bt_host`'s `h4`, `uart` and `bcm` with the Broadcom branch of the bring-up;
  `tests/bt_h4_host.rs` (11 tests, built by Cargo with `bt_host` through its `[[test]]` entry and run by
  `scripts/host_tests.sh`'s `bt_host` line, so it is kept out of the `tests/*_host.rs` loop). Each test was checked to
  fail without its code: the scan inside a rejected header, the plausibility rules, the boundary-flag rule, the stall
  rule, the first poll's restart, the queues by kind, reading until the channel is empty, the Broadcom branch, a
  name not given not stopping the bring-up. Host evidence only (MC-12.2).

## Related

- 100004-KRN-0370 (the Zero 3's UART5; the H5's shape accepted there), 100004-KRN-0369 (one pin lent to a driver),
  100000-KRN-0222 (the console as a byte channel), 100004-MOB-0015 (`bcm_fmac`, the same module's Wi-Fi),
  100004-MOB-0017 (WL_REG_ON on PA9 by U-Boot's preboot).
- [700-BLT-0001](700-BLT-0001-bt-hci-the-rtl8821c-up.md) (`bt_hci` over USB), [requests-BLT.md](requests-BLT.md)
  (the A733's AIC8800 on a UART: this transport serves it, its own power, firmware and baud are its own).
