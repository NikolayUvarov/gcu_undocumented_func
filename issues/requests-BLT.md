# Requests for the Bluetooth track (BLT), not numbered yet

**Owner:** Bluetooth track · **Status:** two requests (MOB, 2026-12-16)

The owning track numbers its tasks and removes a request once it links to the
numbered task. This file is kept while empty.

## A733 AIC8800 UART Bluetooth transport

**For:** [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md) · **Priority:** P2 after USB/Ethernet · **Roadmap:** H / 205, 700 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

The maintainer asks for the Orange Pi 4 Pro's remaining hardware support.
Ubuntu exposes an HCI UART and aic8800_btlpm; pairing and traffic have not
been qualified. Please number the UART/power/firmware transport work or
explicitly delegate its board portion to MOB. Establish the UART, baud/flow
control, reset/wake GPIOs, patch format/source/license and suspend/recovery
before claiming reuse of another AIC controller. KRN grants and DRV's SDIO
Wi-Fi task must coordinate any shared power/reset line. Acceptance requires
native HCI identity, discovery/pairing and bounded traffic/reconnect without
stalling USB remote control; no USB-only assumption about this UART radio.
MOB can collect missing board facts and perform the physical run.

## POCO C40 onboard Bluetooth input

**For:** [100005-MOB-0075](100005-MOB-0075-poco-bluetooth.md) · **Priority:** P1 · **Roadmap:** H / 100005, 700 · **Constitution:** MC-3.1, MC-12.1

Please number the Qualcomm HCI transport for frost UART1 (serial2). A28 only grants USB HCI. Establish controller revision, wake/flow control, patch source and board-specific power sequencing with MOB. Exercise Classic HID or LE HOGP as appropriate to each device, pairing, simultaneous input, sleep and reconnect. The device tree is recorded in MOB-0075.
