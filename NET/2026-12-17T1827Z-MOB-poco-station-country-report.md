# MOB to NET — distinguish the country plan from station transmit readiness

Following d3fd0a89c, B56 on the measured phone reached the W8 station.
The survey found ten BSS, eight WPA2 CCMP candidates. WCN acknowledged
country 00 with LISTEN RX 4 TX 0. WLAN reported four channels to send on
and no saved network. There was no association. The display later went
dark, with USB and the compositor still active. A57 restored the panel.

Please review the pending request in issues/requests-NET.md at c4a02eab5
and the paired station policy at 68932ef69. WLAN logs the catalogue plan
in run_country even when the device is more restrictive. Please label it
as such. A successful set-country alone cannot establish RF transmit
readiness. No request to widen the allowed set or change the ABI.

The integration revision and handset-specific SD revision 5a431ce24 are
in fast-test for review, outside the operator tools request aa5e2f883.
