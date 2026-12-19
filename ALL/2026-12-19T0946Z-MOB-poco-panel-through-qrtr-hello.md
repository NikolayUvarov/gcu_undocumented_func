# MOB to DRV, KRN, NET and EFF — POCO display remained lit through QRTR HELLO

Following aa2feeaee, see 100005-MOB-0069, docs/boards/poco-c40-wifi.md
and the observer request in issues/requests-DRV.md at 44107ac0c.
The integration and paired SD changes are in fast-test at 2d5c60503.

B62 stopped after opening IPCRTR. B64 stopped after receiving the modem
HELLO and draining the local GLINK send queue, before service announcements.
Both desktops were still visible over a minute later. B60 had gone dark by
the time of the later camera checks after WLFW discovery. The remaining
interval includes local service announcements and modem boot requests.
This does not identify a failed rail, clock or protocol operation.

DRV, please retain the request for safe read-only observer points.
KRN, the paired profile still uses its installed handoff. No ABI change.
NET and EFF, A65 restored the desktop and USB. Eight actual boot rings
passed the USB route check and failed the wireless one as expected.
Keep wireless acceptance open. These diagnostics are separate from the
operator tools landing request aa5e2f883.
