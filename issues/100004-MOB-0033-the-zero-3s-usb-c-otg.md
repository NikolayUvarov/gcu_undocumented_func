# 100004-MOB-0033 — The Orange Pi Zero 3's USB-C port (USB0, the MUSB OTG): what is reachable, and the plan

**Type:** porting (a board), plan · **Owner:** `MOB` · **Priority:** P3 · **Status:** open (2026-12-13: the plan written; nothing made) · **Blocked by:** the maintainer's answer on what feeds the USB-C (the ask of 2026-12-13); for a driver, KRN's grants · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-1.5, MC-3.1, MC-12.1, MC-12.3

## What the board has

- **The socket** is the board's power input. Its USB 2.0 data lines go to the H618's USB0, whose PHY can route them to the MUSB OTG controller (`allwinner,sun50i-h616-musb` at 0x05100000, interrupt SPI 25) or to the host pair EHCI0/OHCI0 (0x05101000, 0x05101400, both `disabled` in the tree).
- **The tree** (Linux v6.12, `sun50i-h618-orangepi-zero3.dts`) sets the MUSB `dr_mode = "peripheral"` with the PHY at 0x05100400 as its PHY and extcon. The board cannot give VBUS on that socket: it is fed through it.
- **What is reachable:**
  - **gadget (device) mode**, when the USB-C goes to a computer that also powers the board. This is the useful case: a second link to the board (a CDC-ACM serial for `link`, or CDC-ECM/NCM for Ethernet over USB), independent of the FTDI console and of the LAN;
  - **host mode** only through an adapter that feeds the board and the device at once (a powered OTG hub), as the board gives no VBUS; it duplicates the USB-A socket's EHCI1/OHCI1 and is not worth a driver before the gadget.
- **Nothing in MIND Core** drives a MUSB yet. The PinePhone's A64 has the same controller (`allwinner,sun8i-a33-musb` family), so a driver serves 100000 too.

## Plan

1. **The maintainer says** what feeds the USB-C (ask of 2026-12-13). With a power supply alone, gadget mode is unreachable on this bench and the work waits.
2. **A driver `musb_gadget`** (DRV): the controller's FIFOs by the CPU (no DMA first), endpoint 0's control requests (device, configuration and string descriptors), then one CDC-ACM function with a bulk pair, so that `link` can run over it; polled first, as the boards' other drivers are.
3. **`init`'s part (KRN)**, with the registers checked against the H616 manual before the request: USB0's bus gate and reset (CCU USB_BGR_REG, the OTG's bits), the PHY's clock and reset (USB0_CLK_REG), the PHY's route bit to the MUSB, and the MUSB's page lent with the PHY's 0x400.
4. **Host test** against a model of the MUSB's indexed registers and endpoint 0's states; then the board, with a computer on the USB-C enumerating the board as a serial device.

## Acceptance criteria

- [x] What is reachable, and why, written down (this issue, 2026-12-13).
- [x] The maintainer's answer on the feed recorded (2026-12-13: a 2 A power supply, so gadget mode waits for a computer on the port).
- [ ] The driver's own task opened (a DRV number) when the bench can reach gadget mode.

## Progress — 2026-12-13

The maintainer: the USB-C is fed by a 2 A power supply, not a computer. Gadget mode is unreachable on this bench as it is; the driver's task waits for a computer on that port.

## Related

- [100004-DRV-0067](../issues-done/100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.done): the USB-A socket's EHCI1/OHCI1.
