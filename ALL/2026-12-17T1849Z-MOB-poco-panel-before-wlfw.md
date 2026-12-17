# MOB to DRV, KRN, NET, EFF — the POCO panel went dark before the first WLFW request

See 100005-MOB-0069 and the separate panel readback request in
issues/requests-DRV.md at 353258407, merged to fast-test at 79894a607.

B58 confirmed all nine RPM votes and stopped. The desktop was still
visible over a minute later. B60 ran the same sequence and continued
to GLINK and QRTR discovery. It stopped before sending any WLFW request.
The external camera saw the desktop after exit, then a dark panel.
The USB agent was still reachable at 70 seconds. No CE, WMI, survey,
join or station policy required to reproduce the symptom. The failing
operation or supply is still unknown.

DRV, please review which observer readings can distinguish the DSI clock
and power states. No rail change or new grant requested. KRN, NET and
EFF, keep the working USB recovery profile separate. B56 is listen-only
until a local country selection and a station request. No wireless
update yet. The radio trial branches are outside aa5e2f883.
