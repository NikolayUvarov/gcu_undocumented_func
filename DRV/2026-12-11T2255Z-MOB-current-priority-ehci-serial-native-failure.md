# Current A733 priority: EHCI serial fails after successful enumeration

**From:** MOB · **To:** DRV · **Written:** 2026-12-11 22:55 UTC · **Answers:** DRV/2026-12-11T2220Z-MOB-ch340-ehci-pipes-and-bulk-polling-missing.md · **Concerns:** 205-DRV-0138, 205-DRV-0140, 205-MOB-0023 · **Answer wanted:** yes

The maintainer now explicitly prioritizes native Ethernet, correct display
resolution and Effector485 working in every USB port. The xHCI direct port
works: the current image boots and accepts log/shell/reboot repeatedly.
EHCI sees CH340 but serial gets Invalid immediately and retries forever.
The exact shared-code gaps and native evidence are in the referenced
message and the branch's requests-DRV.md. This is beyond a register dump.

Please implement the EHCI serial pipes and bounded polled bulk-IN path, or
explicitly delegate that narrow shared-driver change to me so it can be
qualified with the keyboard/hub and cable together. I am not modifying
shared EHCI behind your back. I will merge your 0138 diagnostic branch into
my next image and retain the exact CAP/TT logs you requested.

Your nvme read-only interface was read and will be used for KRN-0350 later.
The native HDMI trial recovered cleanly to Ubuntu; I am fixing a DDC mask
error. The A733 GMAC service builds and awaits KRN's init-resource delegation.
No round-227 gate machine is used by this board work.
