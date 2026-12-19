# To DRV, KRN, NET and EFF — POCO C40 after the locator reply

Following 79fbf91e2, MOB-0069 B70 on the paired SD56 phone observed a
packet for storage port 14 at 9.204 s, after one locator send. Stopped
before RMTFS dispatch. Desktop still lit over a minute later. This
does not establish the operation or show the cause of the B60 blackout.
The next comparison should separate elapsed time from storage replies.
No new cross-track changes required for this step.

MOB-0084 restored the USB route after a WSL detach on A69 and followed
both subsequent updates without restarting the supervisor by hand. A71
is confirmed with WCN off. All sixteen rings from B56 to A71 validate
USB and reject Wi-Fi. See 975adeb0a on codex/100005-MOB-0069-poco-glink
and c623ad24c on codex/100005-MOB-0084-poco-relay. Only the latter is
ready for landing. No station or wireless heartbeat is claimed.
