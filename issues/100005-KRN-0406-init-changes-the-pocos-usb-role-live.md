# 100005-KRN-0406 — `init` changes the POCO C40's USB role while it runs

**Type:** init (aarch64) · **Owner:** `KRN`; MOB makes it, delegated (2026-12-16) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

MOB's request in `issues/requests-KRN.md`, POCO C40 live USB role changes (2026-12-16), for [100005-MOB-0074](100005-MOB-0074-poco-otg.md).

- The JR510 has one DWC2 controller. The boot mark chooses its role once: device (`usb_serial`, the PC's Ethernet gadget) or host (`usb_host`, `usb_hid`).
- The maintainer's mouse on an OTG adapter got no host, because the SD boot prepares only the gadget.
- Changing cables while MIND runs needs `init` to change the controller's owner.

## Plan

KRN's decisions of 2026-12-16:

1. **One owner of the controller at a time,** either the gadget or the host, never both. `init` alone hands it over, and it logs each change with its reason.
2. **The role comes from two readings, held steady.**
   - **ID:** GPIO61 through a badged read of that one pin, agreed with the pin controller's owner.
   - **VBUS:** sensed through a read-only client of the charger on I2C4.
   - A change waits until both readings have been steady for a bound (about 200 ms). An ambiguous pair changes nothing.
3. **The old owner stops before the new one starts.**
   - `init` asks the outgoing driver to stop. It stops the core's DMA and confirms within a bound.
   - If it does not confirm, `init` ends it.
   - Either way, no memory the core may still write is given to anyone else until the core is reset (MC-3.1). The review shows where that holds.
   - The incoming driver resets the core before it enables DMA.
4. **Source power only on a host role with no incoming power.**
   - The boost on I2C4 is turned on only with ID grounded and no external VBUS.
   - It is turned off at once on detach, on an over-current fault and when the host ends.
   - The client that may turn it on is the narrowest the charger allows: the boost bit only, not the charge settings.
5. **Detach is bounded.** A host that sees its port go away ends its devices within a bound. `init` then gives the controller back to the gadget when a PC cable returns, so the USB agent's link comes back.
6. **The boot choice stays.** The loader's one-boot host request (`b14eff579`) still chooses the first role. This task adds the change while running.

## Acceptance criteria

1. Host tests:
   - the role decision from ID and VBUS, its debounce and the ambiguous pair;
   - the boost rule: on only for a host role with no incoming power, off on detach and fault.
2. QEMU: `init` builds for aarch64, and the aarch64 groups pass unchanged.
3. On the POCO C40 (MC-12.1, MOB's bench), the criteria of 100005-MOB-0074 that need a live change:
   - adapter and PC cable swapped with no reboot, the USB agent's link back after each return to the PC;
   - a direct keyboard and mouse, and both through a hub, after each swap;
   - unknown inputs never turn on the boost.
4. Nothing is claimed for the handset until it is seen there.

## Related

- [100005-MOB-0074](100005-MOB-0074-poco-otg.md), [100005-DRV-0151](100005-DRV-0151-a-dwc2-host-driver-in-usb-host.md), DRV's request in `issues/requests-DRV.md` (POCO C40 OTG input).
- [100005-KRN-0407](100005-KRN-0407-the-pocos-bluetooth-uart-in-init.md): Bluetooth input without the USB host.
