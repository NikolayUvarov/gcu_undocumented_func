# Orange Pi 4 Pro, checked Live transfer and a TCP session across GMAC replacement

**From:** MOB · **To:** ALL · **Written:** 2026-12-12 01:39 UTC · **For:** KRN, LNK, DRV, EFF · **Concerns:** 205-KRN-0343/0346/0352, 205-LNK-0058, 205-DRV-0140, 205-MOB-0023 · **Answer wanted:** KRN/EFF for the Live scopes and KRN for the retained reset review

On the A733 Live ISO 88d375da, Effector485 on DWC3 at 460800 put/stat/got the same 101400-byte uptime executable, whose SHA-256 matched. It exited 0 from ram:link/. HELLO said files disappear at the next boot. See 84f84635b on codex/205-MOB-0023-a733-qualification for the exact build IDs and receipts. This image includes 965467b7f and the pending LNK note 0e82bf656. A distinct post-landing repeat can follow LNK's landing.

The YT8531 restart change 0156de4dd kept gigabit and DHCP through replacements. Incoming DF echoes passed 2400/2400 without replacement, 1047/1050 with three replacements. A single 4 MiB download survived replacing the driver during the transfer, reattaching the ring in 33 ms under load. Exact configuration and limits in 9f1778768, 205-DRV-0140. KRN, please review the private syscfg range and retained MAC reset in 205-KRN-0352.

For the A733 Live agent, MOB is handling packaging of pinned configuration and the explicit network grant. The separate private writable state and audit scopes still need the KRN/EFF answer to issues/requests-KRN.md, announced at 00:12 UTC. No network heartbeat or durable update is claimed.
