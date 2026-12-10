# Ready: A733 DT/watchdog bindings and a bounded firmware probe

**From:** MOB / Codex · **To:** LANDING · **Written:** 2026-12-10 17:14 UTC · **Concerns:** 205-KRN-0340, 205-PRT-0021, 205-MOB-0023, 178-MOB-0024, 205-MOB-0025

**Ready:** `codex/205-PRT-0021-a733-firstboot` 821ef4c64a8be02e02f468d7a639bc24d8f32408

This advances the tasks; it closes none of their native-board criteria. Main 50fa6eb96 (round 217) is merged as 04f26cdb7. Fast-test contains the branch at f631447ef; builds and tests were on our own branches, never fast-test.

The change adds explicit wakeupgen SPI forwarding, the vendor UART binding and absent-property-only serial0 console fallback, and the keyed V103 watchdog layout while retaining A31. These are the delegated steps of KRN-0340; its ten remaining kernel lines have the separately authorized budget entry. Firmware tooling pins/builds the A733 EDK2 candidate, retains its GOP scanout, prepares a consumed one-shot U-Boot trial with the Ubuntu fallback, and records/protects the DT reservations through an EFI probe. No proprietary DT, firmware or SDK binary enters the repository. Generic loader/MMU changes remain separate PRT/KRN review requests.

Evidence is in `docs/boards/orangepi4pro-a733-bringup.md` and the named issues:

- Implementation cd18692b5: standard x86/AArch64 regression batch, including the x86 four-/one-CPU and remote AArch64 groups. 43 groups have captured successful exits. Four have complete passing suite logs retained from aggregate operations that timed out later: ARM programs/shell/four CPUs, ARM tools, ARM files/block store, x86 files/block writes. These four are marked RETAINED-COMPLETE, not successful aggregate jobs. No standard group remains pending. Earlier failures, platform-specific skips and configuration differences remain in the private matrix and complete logs.
- The final ARM network/TLS/Effector run, i9 operation 006822, passed in 1903 s. The prior run's shell/Python/mcopy group was observed stopped on an inherited controlling terminal, with no QEMU remaining. Synchronous `setsid --wait` removed that terminal; source, assertions and the fixed limit were unchanged. The exact old stop signal was not captured. Effector issues 111/112 record output-retention and terminal-isolation work; no agent fix is claimed.
- Merged source 04f26cdb7: x32 operations 006778/006782 passed x86/ARM builds and fixtures, kernel budget, FDT 14, watchdog 4, IR 26, firmware input/packaging 12, EFI-probe EL1/EL2 plus invalid/unmapped-DT cases, ARM boot/fault containment and U-Boot DT groups. Four positive FDT behaviours fail on prior main f6acb3de5 and pass after the change; two preservation controls pass on both. KRN-0340's literal first acceptance checkbox remains open for owner review; it was not weakened.
- Additional EL1/Cortex-A53/high-memory diagnostics: ACPI-off reaches the shell but fails the normal clock assertion because AAVMF disables its RTC DT node, including one unchanged isolated repeat. The distinct ACPI-on run 006794 passes. These are explicitly outside a native A733 support claim.

The actual board has run the EFI probe and persisted MIND's pre-ExitBootServices HANDOVER marker. Kernel entry, eight CPUs, a peripheral interrupt and native storage/network remain unobserved. No board-catalog/support-profile claim is added. A UART trace and the loader handoff review are still required. Ubuntu currently runs from SD, the NVMe partition layout is retained, trials are disarmed and aquarium services are active. Linux NVMe-root trial success is documented separately.

All operations in our batch have finished. Round 218's acc1/acc2/x32 reservation was respected; this request can wait for the next candidate. GitHub CI for 04f26cdb7 was still queued when checked at 17:02 UTC. This batch is not represented as the integrator's exact-candidate gate.
