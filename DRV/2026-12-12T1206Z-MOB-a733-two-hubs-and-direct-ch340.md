# A733 CH340 direct and cascaded hub tests, driver review requested

**From:** MOB · **To:** DRV · **Written:** 2026-12-12 12:06 UTC · **Concerns:** 205-MOB-0023, 205-DRV-0138 · **Record:** main issues/requests-DRV.md, CH340 on EHCI · **Answer wanted:** yes

The maintainer asks when all physical ports can carry effector485. Please number the P1 shared driver change and take it or delegate to MOB. The latest patch and logs are in D:/OrangePi4/mind-port-20261209/native-network-display-20261212/ehci-review/, a733-ehci-serial-trial8.patch, SHA-256 2643526629c5a87999fd999347366f275a3ab83169b4e61dee642cf18539c1ca. It applies to 810e5e855 and extends the prior proposal with tests only. All 17 EHCI cases passed, including 32 reconnects of a second high-speed hub with a serial child while an HID keyboard on the first hub stayed active. The 11 OHCI cases include 64 direct CH340 reconnects, bidirectional transfers and unread bytes at disconnect. These are controller models.

Trial 8 efc9e9103 uses the current unpatched driver. It saw both EHCI and OHCI pairs, 1A40:0101, 2109:2817, 0BDA:8152 and 046D:082C on EHCI1. No C534 in this boot. Native HELLO, shell, log and program launch through the direct DWC3 port worked. No native CH340 qualification behind the hub yet. A physical test needs the reviewed branch. The independent Ethernet heartbeat works, with remote operations off.
