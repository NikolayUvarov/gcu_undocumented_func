# 100004-KRN-0370 — The Zero 3's UART5 in init, for a modem's driver

**Type:** `init`, the loader's handoff · **Owner:** `KRN`; MOB may make it on its own branch under this number (delegated 2026-12-13) · **Priority:** P2 · **Status:** open · **Blocked by:** UART5's node and pin group in U-Boot's tree (`tree-enable`, MOB's); a second instance of `uart_serial` (LNK's, asked by MOB) · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.4

## Problem

MOB's request of 2026-12-13 (`KRN/2026-12-13T0717Z-MOB-a-gpio-pin-and-a-uart-for-a-modules-driver.md` on `internal-dev-messages`), for 100004-MOB-0037.

- A modem needs a UART.
- `uart_serial` (LNK's) serves `serial.wit` 1.1 for the link. It drives a PL011, a 16550 at ports, or the kernel's console channel (100000-KRN-0222).
- The boards' UARTs share pages:
  - the H616's UART0 to UART3 share 0x05000000;
  - the H5's UART0 to UART3 share 0x01C28000, with UART0 the console.
- The H616's UART4 and UART5 share 0x05001000 without the console. UART5, PH2 and PH3, is on the Zero 3's header (pins 8 and 10, to be checked on the board).
- U-Boot's tree leaves UART5 disabled and has no pin group for it.

## Plan

1. **The node comes from the firmware's tree:** `tree-enable` gains a Zero 3 entry and UART5's pin group, and the maintainer writes that U-Boot.
   - The kernel does not add or enable it.
   - A node the firmware calls `disabled` stays disabled for the kernel (the same answer as for the H5's TWI0 in [100004-KRN-0366](100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md)).
2. **One boot image, configurable:** a second instance of `uart_serial` (`uart_serial#1`), or a `modem` service later. A new handoff number, the next above `main`'s when this lands.
3. **The binding, on the exact tuple;** anything else is one line and no grant.
   - the root's `xunlong,orangepi-zero3` and `allwinner,sun50i-h618`;
   - UART5 at 0x05001400, `okay`;
   - the page refused if UART4 is enabled, or any other node shares it.
4. **Clocks, reset and pins** by init's masked writes (`NODE_UPDATE`), read first, from a fixed list in the source, as 100004-KRN-0366 does. No CCU or PIO is lent.
5. **The grants:**
   - the page in `SLOT_DEV0`, with the UART's offset in it;
   - no console channel: the console's UART0 stays the kernel's and the link's.

**The H5:** its free UARTs share the console's page.
- The shape KRN accepts is the kernel's console channel extended to a second 16550 in that page, lent to one driver as the console's is to `uart_serial`.
- It gets a number when a module on the H5 needs it.

## Acceptance criteria

- [ ] Host tests of init's binding on the Zero 3's tree:
  - the exact tuple is accepted;
  - each field that differs, an enabled UART4 and a shared page are refused with one line;
  - the masked writes are the list's.
- [ ] The QEMU suites unchanged, and a handoff that differs is refused (MC-12.4).
- [ ] On the Zero 3, recorded with the firmware and build IDs: a loop of TX to RX on pins 8 and 10 echoes through the second instance, and the console and the link are unchanged. A compile is not evidence (MC-12.1).

## Related

- [100004-KRN-0369](100004-KRN-0369-one-pin-lent-to-a-driver.md): the GPIO pin asked in the same request.
- [100004-KRN-0366](100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md): the model of the binding.
- 100000-PRT-0010: the A64's UARTs in one page.
