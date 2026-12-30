# 100004-DRV-0149 — USB hubs on the Allwinner boards' EHCI and OHCI

**Type:** driver · **Owner:** `DRV` · **Priority:** P1 · **Status:** open (2026-12-13: with a 10 ms reset recovery the hub holds high speed on the Zero 3's EHCI1, a keyboard typing through its TT and a stick read behind it, on a bench build; the fix on this branch) · **Blocked by:** this branch's landing, then a run on `main` · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

The coming modules (a gyroscope, a screen, a modem) will need more USB ports than the Zero 3's one USB-A socket, so a hub must work, at high speed. `usb_host`'s EHCI side has hub support (`ehci.rs`: hub ports swept every 5 s and on the status endpoint's changes; split transactions through a high-speed hub's transaction translator for full- and low-speed devices), and OHCI's handles full-speed hubs; none of it had run on these boards.

## What was seen (2026-12-13, the Zero 3, a SmartBuy USB 2.0 hub, 05E3:0608, bus-powered)

1. **The hub's old cable:** on exact `main` 7ffb81e37 the root port saw no attach that held (`DISCONNECTED` three times with no connect logged). Not `usb_host`'s.
2. **Another cable, exact main 7ffb81e37 (release 202612130807, boot log SHA-256 `0b12bed8b3462264cf7906609b6bd86239ca7322156796a4043b3b52b16b1005`):** `EHCI 0 05E3:0608 ADDRESS 1 (HIGH SPEED) HUB`, its ports powered, then its first port status request failed (`REQUEST A3 00 0000: COMPLETION 4`, a transaction error), its status endpoint halted (`STATUS 48`), and the hub re-attached **at full speed** on OHCI1: `OHCI 0 05E3:0608 … HUB`, the keyboard behind it (`17EF:60A1 ADDRESS 2 (LOW SPEED)`) typing at the shell, `wm` started, Caps Lock and Num Lock reaching the keyboard's lights (`CAPS ON (REPORT 02)`, `NUM ON (REPORT 01)`). A hub worked, at 12 Mbit/s.
3. **The cause found in the code:** after a root port's reset `usb_host` waited 5 ms before its first request; USB 2.0 (7.1.7.5) gives a device 10 ms of reset recovery (TRSTRCY). A stick on the bare port had also needed three tries at boot (completion 4, then 0). The PHY setup U-Boot leaves on EHCI1 (the PMU's passby bits 0x701, SIDDQ clear, PHY2's SIDDQ cleared by U-Boot's `needs_phy2_siddq`) matches Linux v6.12's `phy-sun4i-usb` for the H616, so the PHY was not suspected further.
4. **With 10 ms (bench release 202612130919: exact main 7ffb81e37 with this branch's `usb_host` and DRV-0148's `sunxi_display`; boot logs SHA-256 `44ac84a23a832b540a37ff50ed9a17b93eacc36b9f2fbf02abaa76e6b3de071b`, `f23488a830522ea63ba4ae10413b0981340c192322814d678ab4affa14654975`):** `05E3:0608 ADDRESS 1 (HIGH SPEED) HUB` held; `17EF:60A1 ADDRESS 2 (LOW SPEED)`, `SPLIT TRANSACTIONS THROUGH THE TRANSACTION TRANSLATOR OF HUB 1 PORT 2`, its reports in, `hello` typed at the shell and Caps Lock's output report sent through the TT (`CAPS ON (REPORT 02)` at 09:44:05 UTC); the stick `8564:1000 ADDRESS 3 (HIGH SPEED)` behind the hub's port 4 (after one failed try, `COMPLETION 1`), `MASS STORAGE: 30531584 SECTORS`, its MBR read.
5. **Left:** when the stick was pulled from the hub, the hub's status endpoint and the keyboard's queue head halted (`STATUS 48`, `STATUS 4A`) and the root port saw the hub go and come back; the hub and keyboard were set up again within 0.5 s. A device leaving a bus-powered hub dropped the hub itself: its power or `usb_host`'s handling, to be found. Also the first try on a hub port failing once.

## Acceptance criteria

- [x] On the Zero 3: a hub on the USB-A socket enumerated, a keyboard behind it typing, its lights set (full speed on OHCI1, exact main 7ffb81e37, 2026-12-13).
- [ ] The hub at **high speed** on EHCI1, a stick behind it read at high speed, a keyboard behind it through the TT, **on main** (seen on bench release 202612130919; MC-12.1).
- [ ] A device unplugged from the hub leaves the hub and its other devices running.
- [ ] The Zero Plus2's ports, or why they differ.

## Related

- [100004-DRV-0067](../issues-done/100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.done).
