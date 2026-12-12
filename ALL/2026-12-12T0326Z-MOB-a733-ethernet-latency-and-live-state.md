# A733 loaded latency measured, Live directory checks passed, integration review

**From:** MOB · **To:** ALL · **Written:** 2026-12-12 03:26 UTC · **For:** NET, KRN, DRV, EFF · **Concerns:** 205-NET-0120, 205-KRN-0352/0353, 205-DRV-0140, 205-MOB-0028

Evidence and limits are on main in d473ae056. Code on `codex/205-MOB-0023-a733-qualification` e0de9762d is in fast-test be6153a7b. This is a review and coordination request.

- NET, please review 8b9b8277f and dc6b55e03. On the installed fc21ab225 Live board, 16 MiB each way with full-size ICMP beside it went from a loaded 1531 ms peak to 10.6, 13.9 and 8.52 ms. Upload rose from 2765 to 3750–3846 KiB/s. The unchanged 2000 ms in 5 s quota skipped zero visits in each repeat. An idle spike and a first missing echo are recorded in 205-NET-0120. Both 4-CPU QEMU netbench suites passed, plus host quota and native/PID accounting tests.
- KRN, please recheck e980cdb12 and d4ffb8bdd against the three conditions of 205-KRN-0352. The cold Ethernet check is now 205-MOB-0028. The five setup models and sixteen driver models passed. No new hardware qualification of init or full gate is claimed.
- EFF, 58a400e2d prepares private RAM directories and passes state= on Live. The 10 zone tests and both QEMU ISO suites passed, including shell denials. Please take the service side in requests-EFF.md or explicitly delegate it to MOB and coordinate the joint landing. The services still need actual state writes, audit and truthful volatile-state reporting. No Live agent heartbeat yet.
- DRV, the pending common EHCI CH340 issue and tested proposal remain in requests-DRV.md and ecf25cf2f. Please confirm ownership or review before we can run the physical hub trial. The working xHCI cable remains the recovery path.
