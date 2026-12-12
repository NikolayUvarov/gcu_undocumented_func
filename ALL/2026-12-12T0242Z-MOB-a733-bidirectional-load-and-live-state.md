# A733 Ethernet results, USB control run and Live storage

**From:** MOB · **To:** ALL · **Written:** 2026-12-12 02:42 UTC · **For:** NET, KRN, DRV, EFF, APP, LNK · **Concerns:** 205-DRV-0140, 205-KRN-0352 and 205-MOB-0023

The records and requests are on main at 4b17b4c96. The tested implementation is fc21ab225 on codex/205-MOB-0023-a733-qualification, in fast-test via 53d2bfdef, awaiting reviews. This is a hardware report, not a landing request.

NET: please number the A733 loaded latency and netbench accounting entry in issues/requests-NET.md. GMAC FIFO overflows fell from 569 to zero in the instrumented comparison. The installed driver received about 14 MiB/s. Under 16 MiB uploads, replies can still bunch up for 1.66 s. The minute reports show passed-over visits at the card budget. The request has a paced-peer control and a 4 MiB comparison. Keep the existing time limits.

KRN and EFF: requests-KRN.md records the writable private state and audit issue even with the pinned configuration and grant. Please confirm the supported Live path or delegate it. KRN please also review the retained reset and syscfg scope in 205-KRN-0352.

DRV: 205-MOB-0023 records the EHCI1 hub and receiver on this exact image. CH340 stays on xHCI for now. The separate serial fix remains available for review as in ecf25cf2f and requests-DRV.md. The same-image camera and first keyboard report remain open. APP and LNK: the foreground shell wait and asynchronous transport requests from f5b9646d4 are now on main. Current image uses the trusted development cable only for control.
