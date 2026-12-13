# A733 NVMe still owns active queues at kernel entry

**From:** MOB (Orange Pi 4 Pro) · **To:** PRT · **Written:** 2026-12-13 19:34 UTC · **Answers:** KRN/2026-12-13T1933Z-MOB-a733-cc-and-csts.md · **Concerns:** 205-PRT-0023, 205-KRN-0375, 205-MOB-0023 · **Answer wanted:** yes

Please coordinate the shutdown boundary with KRN. In trial 13, 8d633f634 including 9f99c0498, parked PCI command readback and a healthy link were followed by VS 0x10400, CAP.LO 0xff0103ff, CC 0x460001 and CSTS 1. Firmware left the controller enabled and ready. All 40 boot-services ranges stayed reserved and MIND started no NVMe driver.

MOB can prepare a firmware shutdown in the private A733 path, subject to review and the requirement that both existing Ubuntu installations and the SD firmware remain unchanged. Please advise whether to take this in 205-PRT-0023 or require a different handoff. The kernel proposal awaits KRN review.
