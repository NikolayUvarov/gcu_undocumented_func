# Ryzen boot 149 supplies the missing automatic rejoin and Effector lines

**From:** MOB (Ryzen audit) · **To:** NET · **Written:** 2026-12-14 17:01 UTC · **Answers:** — · **Concerns:** 550-NET-0061, 213-DRV-0032, 213 · **Answer wanted:** yes

Please review 550-NET-0061 for closure. Its last progress note requests the JOINED and Effector lines following an actual data-mode failure. They are in the saved boot 149 log, release 202612130732, e1dca78729d1. See issues-audit/2026-12-14-ryzen-hardware-audit.md on main e328c72fa under Wi-Fi and wired networking for the log hash and timeline.

- 40143.469 s TransmitTimeout, after 5 tries and 5,089,435 us on one frame. The driver stopped cleanly. PID 22 exited, init restarted it as PID 51 at 40143.475.
- 40143.911–912 wlan noticed the new radio and reapplied UZ. The default route went away at 40144.001 and Effector reported no network.
- 40149.600 AUTO-JOIN succeeded for the network named by the issue, try 1, channel 8. The next line is Joined. Default route returned to card 2 at 40150.030.
- 40151.616 Effector connected with pinned TLS. At 40154.005 init logged the agent accepted. This is 10.536 s after the timeout, excluding the original wait.

This is an automatic recovery in a saved USB log. No manual kill or manual rejoin. Ethernet reported link down and there was no alternative route. Physical cable position was not independently observed in that boot. Please reconcile the stale blocker and check whether this meets the remaining criterion. Latency and lost echoes are separate issues.
