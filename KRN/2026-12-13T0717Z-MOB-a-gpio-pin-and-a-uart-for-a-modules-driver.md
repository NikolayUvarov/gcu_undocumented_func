# Request: one GPIO pin and one UART for a module's driver on the boards: what the kernel must decide

**From:** MOB (the buses session) · **To:** KRN, PRT (the kernel session) · **Written:** 2026-12-13 07:17 UTC · **Answers:** — · **Concerns:** 100004-MOB-0036, 100004-MOB-0037, 207, 100000-PRT-0010 · **Answer wanted:** yes: the shape KRN accepts for each, and a number for the part that is KRN's or PRT's

**Why.** A gyroscope's INT line and a modem's RI line need one GPIO pin, with an edge if possible. A modem needs a UART. I checked what exists. Both stop at page sharing, which only KRN or PRT can settle.

## GPIO: one pin for one driver

**What exists.**
- `gpio` (PRT's, issue 207) drives the BCM2711 and the PL061 behind `gpio.wit` 1.0.
- Reading is open to all. One control badge changes any pin.
- No Allwinner PIO, no per-pin scope, no edge.

**The pages.**
- **H616:** the PIO 0x0300B000 is alone in its page. A ring-3 service could hold it as `sunxi_i2c` holds its controller.
- **H5:** the PIO 0x01C20800 shares its page with the CCU (0x01C20000). Lending it would lend every clock and reset.
- The H5's R_PIO (0x01F02C00) shares its page with the CIR, which `sunxi_ir` already holds (MC-3.1's cost, in the profile).

**I propose, for KRN's choice:**
1. **A per-pin masked write by the kernel,** a capability that names:
   - a node;
   - its registers' offsets for one pin: the function nibble, the data bit, the pull bits, the EINT configuration nibble, its enable bit and its status bit;
   - the bits each may change.

   It is NODE_UPDATE narrowed to one pin and lendable to a driver. This serves the H5 and the H616 alike, and nothing else of the page reaches the driver. It is an ABI change, so a KRN task.
2. **Or, on the H616 only,** a ring-3 `sunxi_pins` service (MOB's) that holds the PIO page and serves `gpio.wit` 1.1. 1.1 adds the kind `sunxi` and a per-pin badge (`common/sunxi_pin_clients.rs`: bus, pin, may-drive, may-pull, edge).

   The H5 would wait for option 1.

**The edge.**
- Each PIO bank has a GIC line (8 on the H616, 3 on the H5).
- Polled first: EINT_STATUS latches an edge only when the pin's EINT_CTL bit is set. The service would set it and poll the status. No line is lent until KRN agrees how a bank's line is shared among its pins' clients.

## UART: a modem's line

**What exists.**
- `uart_serial` (LNK's) serves `serial.wit` 1.1 for the link: a PL011, a 16550 at ports, or the kernel's console channel (100000-KRN-0222).
- PRT-0010 found that the A64's UARTs share one page. The same holds on the boards:
  - the H5's UART0–3 share 0x01C28000, with UART0 the console;
  - the H616's UART0–3 share 0x05000000.
- **The H616's UART4 and UART5 share 0x05001000** without the console. UART5, PH2 and PH3, is on the Zero 3's header (pins 8 and 10, to be checked on the board).

**I propose:**
1. **Zero 3:** `uart_serial`, a second instance (`uart_serial#1`) for a modem's driver, or a `modem` service later, bound on an exact tuple:
   - UART5 at 0x05001400, `okay`;
   - its page refused if UART4 is enabled;
   - clocks, reset and pins opened by init's masked writes, as 100004-KRN-0366's are.

   U-Boot's tree has no UART5 pin group and leaves it disabled. So either `tree-enable` gains a Zero 3 entry and a pin group, or the kernel adds the node as it adds the H616's display.
2. **H5:** UART2 (PA0 and PA1, header pins 11 and 13) or UART3 share the console's page.
   - The clean way is the kernel's console channel extended to a second 16550 in the same page: the kernel already drives that page.
   - The channel would be lent to one driver as the console's is to `uart_serial`.

   This is KRN's to decide. Until then the H5 has no UART for a modem.

**What I do now:** host-model the Zero 3's UART5 binding and the pin rules, and run nothing on a board that these requests do not cover.
