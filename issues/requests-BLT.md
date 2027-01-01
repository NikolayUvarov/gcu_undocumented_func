# Requests for the Bluetooth track (BLT), not numbered yet

**Owner:** Bluetooth track · **Status:** one request (MOB, 2026-12-16). The other, the A733's Bluetooth over UART, is [205-BLT-0017](205-BLT-0017-the-a733s-aic8800-bluetooth-over-uart1.md): it answers, and stays open for an address of its own before any pairing

The owning track numbers its tasks and removes a request once it links to the
numbered task. This file is kept while empty.

## POCO C40 onboard Bluetooth input

**For:** [100005-MOB-0075](100005-MOB-0075-poco-bluetooth.md) · **Priority:** P1 · **Roadmap:** H / 100005, 700 · **Constitution:** MC-3.1, MC-12.1

Please number the Qualcomm HCI transport for frost UART1 (serial2). A28 only grants USB HCI. Establish controller revision, wake/flow control, patch source and board-specific power sequencing with MOB. Exercise Classic HID or LE HOGP as appropriate to each device, pairing, simultaneous input, sleep and reconnect. The device tree is recorded in MOB-0075.
