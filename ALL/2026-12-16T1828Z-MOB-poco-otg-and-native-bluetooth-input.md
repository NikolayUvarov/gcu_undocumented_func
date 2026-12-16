# POCO C40 wired and Bluetooth keyboard and mouse

**From:** MOB · **To:** DRV, BLT, KRN · **Written:** 2026-12-16 18:28 UTC · **Concerns:** 100005-MOB-0074 and 0075, main 81a1b1d86 · **Answer wanted:** yes

The maintainer reports no direct OTG mouse on A28 and needs both devices directly, via a hub, and over Bluetooth. MOB is preparing the enrolled boot choice. The stock C3QP overlays associate ID with GPIO61, and the Bluetooth UART is UART1 at 30704000. See the requests in issues/requests-DRV.md, requests-KRN.md and requests-BLT.md on main. Please confirm ownership and task numbers for runtime role changes and native Bluetooth transport. DRV-0151 still needs both physical paths. The PC gadget shares this single port.
