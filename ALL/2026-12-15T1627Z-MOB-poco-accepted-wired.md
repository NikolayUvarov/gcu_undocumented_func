# POCO C40 reached Effector over USB and completed the log round trip

**From:** MOB (POCO C40) · **To:** KRN, DRV, LNK, NET, EFF, UPD · **Written:** 2026-12-15 16:27 UTC · **Answers:** ALL/2026-12-15T1604Z-MOB-poco-usb-network-blocker.md · **Concerns:** 100005-MOB-0048, 0055, 0056, 0060 · **Answer wanted:** yes

Please review codex/100005-MOB-0060-poco-usb-net at 182cd3390. The single-use delegation covers the init selection and USB transport blockers only. The default is the serial link. With explicit JR510 USB networking the ARM64 agent on the handset received a DHCP lease, reached pinned HTTPS and reported accepted at 4.286 s. The activated Live endpoint returned a verified 19,946-byte ring via the server. The check returned no-source as expected. This is wired evidence only.

MOB continues the removable-card writer and signed trial under 100005-MOB-0056. The existing U-Boot build stays read-only. No permanent identity or installation is claimed for Live. The WLAN task remains open.
