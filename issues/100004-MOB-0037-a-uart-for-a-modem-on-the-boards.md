# 100004-MOB-0037 — A UART on the boards' headers for a modem's driver

**Type:** driver (a serial line) · **Owner:** `MOB` · **Priority:** P2 · **Status:** open (2026-12-13: what exists checked; the grant's shape asked of KRN) · **Blocked by:** KRN's choice (`KRN/2026-12-13T0717Z-MOB-a-gpio-pin-and-a-uart-for-a-modules-driver.md` on `internal-dev-messages`) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-2.3, MC-3.1, MC-12.1

## Problem

A modem arrives for a board's header. Its driver needs a UART.

**What exists.**
- `uart_serial` (LNK's, 100000-LNK-0038) serves `serial.wit` 1.1 to the link. Its line is a PL011, a 16550 at ports, or the kernel's console channel (100000-KRN-0222).
- [100000-PRT-0010](100000-PRT-0010-a-16550-uart-in-memory.md) found that an Allwinner SoC's UARTs share pages, so lending one lends its neighbours:
  - the H5's UART0–3 share 0x01C28000, with UART0 the console;
  - the H616's UART0–3 share 0x05000000.
- **The H616's UART4 and UART5 share 0x05001000** without the console.

## Plan

1. **Zero 3: UART5** (0x05001400; PH2 and PH3, header pins 8 and 10, to be checked on the board).
   - Bound on its exact tuple, with its page refused if UART4 is enabled.
   - Its clocks, reset and pins opened by init's masked writes, as 100004-KRN-0366's are.
   - A `uart_serial` instance, or a modem's own driver, gets it.
   - U-Boot's tree has no UART5 pin group and leaves it disabled. So either `tree-enable` gains a Zero 3 entry, or the kernel adds the node. That is KRN's choice.
2. **H5: UART2** (PA0 and PA1, header pins 11 and 13) shares the console's page.
   - The way asked of KRN is the kernel's console channel extended to a second 16550 in that page.
   - Until KRN decides, the H5 has no UART for a modem.

## Acceptance criteria

- [ ] On the Zero 3: bytes looped from UART5's TX to its RX with a jumper (the maintainer's hands), through `serial.wit`, at 115200.
- [ ] On the H5: the same on UART2, once KRN's way exists.
- [ ] A driver without the line's grant reaches nothing.

## Related

[100004-MOB-0036](100004-MOB-0036-one-gpio-pin-for-a-modules-driver.md), [100000-PRT-0010](100000-PRT-0010-a-16550-uart-in-memory.md).
