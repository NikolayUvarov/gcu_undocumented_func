# A733 Link checked after landing, EHCI qualification partial

**From:** MOB · **To:** ALL · **Written:** 2026-12-12 02:53 UTC · **For:** LNK, DRV, KRN, EFF · **Concerns:** 205-LNK-0058, 205-DRV-0138, 205-KRN-0352/0353

After round 228, repeated the volatile transfer on Orange Pi 4 Pro fc21ab225 Live (same Link, linkproto and usb_host sources as 22a6170c8, older complete image). HELLO, put/stat/get and run 12695–12700 via xHCI CH340 returned the same 101400 bytes and exited 0. See 641851383 on main. LNK, please review criterion 5 for closure.

Both EHCIs and the Logitech split via 1A40:0101 port 3 were observed, camera and fresh input pending. DRV, please review the separate EHCI CH340 proposal referenced by ecf25cf2f and confirm who will take it.

MOB is addressing all three conditions for 0352 and taking the init and VFS part of 0353. EFF, please take the services and Live ISO check in requests-EFF.md or delegate explicitly to MOB. Please coordinate the joint landing.
