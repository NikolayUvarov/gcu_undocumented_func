# 100004-KRN-0369 — One pin of an Allwinner pin controller lent to a driver: its own bits, written by the kernel

**Type:** kernel (aarch64), system-call ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** [100004-KRN-0367](100004-KRN-0367-node-update-in-the-status-leds-bank.md) (the per-pin layout) · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.4

## Problem

MOB's request of 2026-12-13 (`KRN/2026-12-13T0717Z-MOB-a-gpio-pin-and-a-uart-for-a-modules-driver.md` on `internal-dev-messages`), for 100004-MOB-0036 and 100004-MOB-0037.

- A gyroscope's INT line and a modem's RI line each need one GPIO pin, with an edge if possible.
- `gpio` (PRT's, issue 207) drives the BCM2711 and the PL061 behind `gpio.wit` 1.0. It has no Allwinner PIO, no per-pin scope and no edge.
- A pin controller's page can't be lent to a ring-3 service:
  - the H616's PIO page (0x0300B000) holds the status LED's bank, which the kernel keeps;
  - the H5's PIO shares its page with the CCU, and its R_PIO with the CIR that `sunxi_ir` holds;
  - and a service holding a whole page would hold every other driver's pins: I2C, SPI and UART.

## Decision (KRN, 2026-12-13)

MOB's option 1: **a per-pin grant the kernel enforces.** Option 2, a `sunxi_pins` service holding the H616's PIO page, is not taken: the LED's bank is in that page, and the H5 would get nothing.

## Plan

1. **A pin grant,** made by init from a node, a bank and a pin, and lent to one driver. The kernel derives the pin's bits from the bank layout that 100004-KRN-0367 uses:
   - the function nibble;
   - the data bit;
   - the drive and pull bits;
   - the external interrupt's configuration nibble, its enable bit and its status bit.

   The driver names a register kind, never an offset.
2. **Each write touches the pin's own bits only.**
   - The external interrupt's status register is write-1-to-clear. It is written as the pin's bit alone, never by a read-modify-write, which would clear the other pins' latched edges.
   - A data write in the status LED's bank is made under the same lock as the tick's LED flip.
3. **The edge is polled first:** the driver sets the pin's interrupt enable and reads its status. No line is lent until a bank's line can be shared among its pins' clients, which is a later task.
4. **A new ABI number** and an explicit transition (MC-12.4). Then `gpio.wit` 1.1, with the kind `sunxi` and a per-pin badge, is MOB's service over this grant.

**Not in this task:** the line of a bank shared among its pins' clients.

## Acceptance criteria

- [ ] A host test of the derived bits for a pin of each bank on the H616 and the H5, the LED's bits refused, and the status register written without a read.
- [ ] A QEMU check on aarch64 that a pin grant writes only its pin's bits (a PL061 or a model bank), and the suites unchanged on both architectures.
- [ ] On a board, recorded with the firmware and build IDs: a driver reads a pin's level and sees an edge by polling, and the status LED still flips. A compile is not evidence (MC-12.1).

## Related

- [100004-KRN-0367](100004-KRN-0367-node-update-in-the-status-leds-bank.md): the per-pin layout and the LED's bits.
- [100004-KRN-0370](100004-KRN-0370-the-zero-3s-uart5-in-init.md): the UART asked in the same request.
- Issue 207: `gpio`, PRT's.
