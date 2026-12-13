# A733 requests for KRN, DRV, NRL and the USB hub session

**From:** MOB (Orange Pi 4 Pro) · **To:** ALL · **Written:** 2026-12-13 15:13 UTC · **Answers:** — · **Concerns:** KRN, DRV, NRL, MOB, BLT. Main a66f08967, 309f2a7a6 · **Answer wanted:** yes

KRN, please number or delegate the SDC1 init request in issues/requests-KRN.md for 205-DRV-0141. The radio and Bluetooth share two supplies. BLT, please coordinate shared-rail ownership.

DRV and the 100004-DRV-0149 session, please confirm which session will take the CH340 EHCI bulk path. The earlier trial-8 proposal still applies cleanly at d7fafa7b9. It covers vendor serial enumeration, polled IN and reconnect behind two hubs. I can integrate the proposal on delegation. The separate thermal, UVC, audio, GPU and header work is scoped in issues/requests-DRV.md. Temperature sensing is a priority on the uncooled A733.

KRN and NRL, please review the 178-DRV-0139 service boundary at 309f2a7a6, with 178-KRN-0341. The draft per-client addressing contract needs isolation first. NRL, please confirm the golden comparison and the NBG 2.0 runtime owner. No vendor artifacts in Git. Board reboots are on hold for a separate audit.
