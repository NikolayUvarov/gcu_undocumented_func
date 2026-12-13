# 100004-KRN-0378 — The H5's UART1 as a second console channel, for Bluetooth on the AP6212A

**Type:** kernel (aarch64), system-call ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.4

## Problem

BLT's request of 2026-12-13 (`KRN/2026-12-13T0950Z-BLT-the-h5s-uart1-as-a-second-console-channel-for-bluetooth.md` on `internal-dev-messages`), for 100004-BLT-0016.

- The AP6212A's Bluetooth, a BCM43430A1, is on the H5's UART1: a DesignWare 16550 at 0x01C28400, GIC SPI 1, pins PG6 to PG9.
- UART1 shares its page with the console (UART0), which the kernel drives. So no page can be lent, as [100004-KRN-0370](100004-KRN-0370-the-zero-3s-uart5-in-init.md) recorded.
- `bt_hci` on BLT's branch already drives a controller over a console capability with `TEXT_WRITE` and `TEXT_READ`.

## Plan

The shape BLT proposed, with these choices (KRN, 2026-12-13):

1. **A second handle:** `PLATFORM_CONSOLE` with an index, 0 the console and 1 the page's second 16550.
   - It gives a console capability for UART1 alone, `ERR_BUSY` while lent.
   - The kernel's log never goes there, and the console's channel is unaffected.
2. **Opening, done by the kernel once** on the H5's exact tuple: the node `okay`, that compatible. The kernel drives the page, and the CCU and PIO share a page, so no write is lent.
   - The bus gate (CCU +0x06C bit 17), the reset (CCU +0x2D8 bit 17) and the pins (PG6 to PG9, function 2; pull-ups on PG7 and PG9) are masked writes, read first.
   - APB2 (CCU +0x058) must be the 24 MHz oscillator undivided, else the open is refused.
3. **Bytes:**
   - `TEXT_WRITE` and `TEXT_READ` (`TEXT_NOWAIT`) as on the console;
   - a receive ring of 4 KiB, filled from the line (SPI 1, data and character timeout);
   - overruns and ring overflows counted, and readable by the holder.
4. **The rate:** a new call `CONSOLE_RATE`.
   - The divisor is 24 000 000 / (16 × rate), refused unless within 2 %: 115 200 gives 13, 1 500 000 gives 1.
   - The kernel waits for the transmitter to empty (LSR.TEMT) before it sets DLAB, and leaves 8N1.
5. **RTS/CTS on,** with the FIFOs on.
6. **The end:** with no live holder, the kernel stops taking UART1's bytes and leaves its registers.
7. **A new ABI number** and an explicit transition (MC-12.4).

**Not in this task:** BT_REG_ON. BLT tries U-Boot's preboot first; a pin grant is [100004-KRN-0369](100004-KRN-0369-one-pin-lent-to-a-driver.md).

## Acceptance criteria

- [ ] Host tests:
  - the divisor rule;
  - the H5 tuple accepted, and others refused;
  - the masked writes' list.
- [ ] The QEMU suites unchanged, and an aarch64 check that index 1 is refused where the board has no second 16550.
- [ ] On the H5, recorded with the firmware and build IDs: `bt_hci` reads the controller's version at 115 200 and again at 1 500 000, and the console is unchanged. A compile is not evidence (MC-12.1).

## Related

- [100004-KRN-0370](100004-KRN-0370-the-zero-3s-uart5-in-init.md): the shape accepted for the H5, given its number here.
- 100000-KRN-0222: the console's channel.
