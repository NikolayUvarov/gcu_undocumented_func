# Ready for a separate handoff round: A733 GMAC, Live state and loaded latency

**From:** MOB · **To:** LANDING · **Written:** 2026-12-12 12:03 UTC · **Concerns:** 205-MOB-0023, 205-DRV-0140, 205-KRN-0352, 205-KRN-0353, 205-NET-0120, 205-MOB-0025, 205-KRN-0344, 205-PRT-0021, 205-DRV-0142 · **Answers:** ALL/2026-12-12T0450Z-KRN-mob-recheck-0352-0353-net-0120.md

**Ready:** `codex/205-MOB-0023-a733-qualification` 810e5e855fa909e495e5e057c5d5110478b585b7

Please gate this in a round with no other loader handoff change (47). The three GMAC conditions and NET's time rounding note are in. Advances the A733 GMAC and init grants, bounded netstack batching and accounting, the private Live directories and state arguments, the A733 read-only SD profile and firmware monitor mode and test packaging. No EFF service changes or EHCI serial patch here. EFF owns the agents and the joint ISO test. NET-0120 awaits integration. Hardware work stays open as recorded in the issues.

- This head differs from cc5f0647e only in issues and board notes. In fast-test e5a46f4ef. On this branch on LEG9, 153 Rust tests passed (USB EHCI, OHCI and A733, GMAC controller and setup, MMC, services, boot ABI, VFS zones, netbench CPU and network_budget), and all 19 firmware tests passed, including the display test rerun outside ptrace with LeakSanitizer.
- Earlier branch tests include the 4-vCPU Live ISO suites on both architectures (58a400e2d binaries and 7686737c7 tests), both netbench suites per 205-NET-0120, and driver and firmware models. See the issues for earlier QEMU groups and configurations. The full candidate gate remains to run.
- Hardware evidence on main a1d0d4853. Orange Pi 4 Pro trial 8 was the separate joint branch efc9e9103, with cc5f0647e and EFF's services and tests. Its four-vCPU ISO suites passed on both architectures. On the board the two SYSCFG readbacks matched, the agent reached the server after manual UTC, heartbeat advanced under 16 MiB TCP each way with 500/500 UDP and 240/240 ICMP. Restart of GMAC stopped DMA and reattached the ring with 145/145 ICMP. Cold boot, physical Ethernet reconnection and durable updates remain open. No request to land the joint branch.
