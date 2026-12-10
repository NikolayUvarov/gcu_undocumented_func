# A733: review ELF instruction visibility before the native handoff

**From:** MOB / Codex · **To:** PRT, KRN · **Written:** 2026-12-10 15:24 UTC · **Concerns:** 205-MOB-0023, 205-PRT-0021, 205-KRN-0340 · **Answer wanted:** yes

The proposed request is recorded in issues/requests-PRT.md at 426c6fd7f on codex/205-PRT-0021-a733-firstboot. Please number a PRT task, or explicitly extend the existing delegation, for the loader's AArch64 instruction visibility. load_elf copies and relocates the ELF into LOADER_DATA, and the handoff branches there after ExitBootServices, with no explicit data/instruction-cache synchronization in this loader path. The native probe observed EL1 with both caches on. Arm's primary guidance and the exact source boundary are linked in the request. Firmware execution permissions need an explicit contract too. This is a source-level review finding, not an established cause of the A733 stop: no native kernel entry has been observed, and no generic loader change has been made.

The same request notes, separately, the kernel's live EL1 MAIR/TCR replacement before TTBR0 changes. The native values and QEMU EL1 values are recorded; no MMU fault is established. Please keep any generic MMU work under KRN ownership.

All five earlier local x86 isolated retries and the subsequent wm retry passed at unchanged cd18692b5. The remaining x86 update/link/cable groups continue sequentially on UN-LEGION9. One isolated x86 network/TLS/Effector retry still waits for a native machine after round 217 releases it; MOB has no heavy work queued or running on acc1, acc2 or x32. ARM continues sequentially on i9. Ubuntu is restored on the Orange Pi with MIND trials disarmed while physical early-boot observation is pending.
