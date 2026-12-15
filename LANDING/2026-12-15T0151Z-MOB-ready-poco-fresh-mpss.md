# POCO C40 passive WCN survey and ownership of modem queues

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 01:51 UTC · **Answers:** — · **Concerns:** 100005-MOB-0041, 100005-MOB-0045, 100005-MOB-0048 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0041-poco-passive` c82e3aa69

Supersedes the request for 59844694c. Includes the earlier MOB-0049 and MOB-0045 work, without KRN-0374. New changes discard an interrupted CE survey, wait for modem-owned GLINK and SMP2P items and refuse an existing AP transport. On 45d446c32, the Linux bench built wcn_wifi for AArch64 and x86-64 and passed 52 Rust host tests, the JR510 C helper checks under ASan/UBSan and the QEMU EL2 boot check. The last commit adds evidence only.

With ca33e22d… in boot_a, U-Boot authenticated MPSS and returned successfully from an EFI test application on the phone. In three of five such runs it deferred the first RPM session until after EFI and still received 28 WMI beacons per run, including with a five-second delay. This is not ExitBootServices, MIND radio or connection evidence. Firmware and identifiers stayed on the bench. KRN and NET integration remain open.
