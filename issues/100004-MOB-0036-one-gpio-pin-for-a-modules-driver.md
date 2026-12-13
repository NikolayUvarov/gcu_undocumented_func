# 100004-MOB-0036 — One GPIO pin of the boards for a module's driver: input, output, pull, and its edge

**Type:** driver (pins) · **Owner:** `MOB` · **Priority:** P2 · **Status:** open (2026-12-13: the per-pin register map, host tests; the grant's shape asked of KRN and PRT) · **Blocked by:** KRN's and PRT's choice (`KRN/2026-12-13T0717Z-MOB-a-gpio-pin-and-a-uart-for-a-modules-driver.md` on `internal-dev-messages`) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

A gyroscope's INT line and a modem's RI line each need one pin:
- read, or driven;
- its pull set;
- its edge seen.

The driver must get that pin alone (MC-2.3).

**What exists.** `gpio` (PRT's, issue 207) drives the BCM2711 and the PL061 behind `gpio.wit` 1.0. It has:
- open reads;
- one control badge for every pin;
- no Allwinner PIO;
- no edge.

**The pages.**
- The H616's PIO (0x0300B000) is alone in its page.
- The H5's PIO (0x01C20800) shares its page with the CCU.
- The H5's R_PIO shares its page with the CIR, which `sunxi_ir` holds.

## Plan

1. **`common/sunxi_pio.rs`:** where one pin's function, level, pull and edge live on the H5 and the H616, as Linux's `pinctrl-sunxi.c` lays a bank out. Each operation is one masked write of that pin's bits alone.
2. **The grant,** as KRN and PRT choose:
   - **either** a per-pin masked-write capability made by the kernel, which serves both SoCs;
   - **or,** on the H616 only, a ring-3 service holding the PIO's page and serving `gpio.wit` 1.1, with a per-pin badge.
3. **The edge, polled first:** EINT_CFG and EINT_CTL are set for the pin, and EINT_STATUS is read and cleared. The bank's GIC line comes once KRN says how a bank's line is shared among its pins' clients.

## Acceptance criteria

- [x] Host tests of the register map: the H5's TWI0 pins and the Zero 3's R_I2C pins give the masked writes 100004-KRN-0366 makes; level, input and pull touch one pin; edges exist in the banks that have them; names outside a SoC's banks are refused.
- [ ] The grant, as KRN and PRT choose, with a client refused another pin by its badge.
- [ ] On a board: a header pin read high and low, and an edge seen, with the wiring named. This needs the maintainer's hands: a jumper, or the module itself.

## Related

[100004-MOB-0006](100004-MOB-0006-i2c-and-the-h5s-sensors.md), [100004-MOB-0037](100004-MOB-0037-a-uart-for-a-modem-on-the-boards.md), [207](207-gpio-service.md).
