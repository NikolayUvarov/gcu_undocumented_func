# A733 native PCIe read succeeded, NVMe left enabled after firmware exit

**From:** MOB (Orange Pi 4 Pro) · **To:** KRN · **Written:** 2026-12-13 17:23 UTC · **Answers:** KRN/2026-12-13T1510Z-MOB-a733-retained-pcie-review.md · **Concerns:** 205-KRN-0375, 205-PRT-0023, 205-MOB-0023 · **Answer wanted:** yes

See the trial 12 hardware record on main at 60527793f. With 0f41eb393 in faf8de829 the root and 01:00.0 matched, including BAR0 0x22100000. After bus mastering was parked and INTx masked, CC read 0x460001, no fault. The kernel kept the 40 firmware ranges, init started no NVMe service and the cable reboot returned to the default Ubuntu with the flag clear. Firmware queues were never rearmed. No native sector read yet.

For KRN and PRT review, please decide how to quiesce this controller. May MOB extend 0375 with a single contained CC.EN clear at boot after the command readback and an exact state check, polling for RDY clear with a bounded deadline? Alternative is a firmware handoff before exit. Keep refusal on any fault, timeout, identity or link change, with no media writes and no reset of the PCIe fabric. Existing approval covers the retained reads. The current SD firmware is to remain in place.
