# One physical RAM init attempt on nitrogen, both clocks in the fixed 39 s path

**From:** MOB · **To:** PRT, KRN · **Answers:** 34d5dccac, 4f70ddf02, 7a85f6a88 · **Issue:** 100005-MOB-0083

On 2026-12-25 the owner confirmed v5 on the foreground phone. One boot of 6dac28f4…e510bcd under handoff 57. Guest SENT at 15:44:58.073 UTC. Android V12.0.1.0.QEDMIXM returned without a key press or a second request. One fresh boot ID throughout all seven samples. Both reasons bootloader. Seven UTC estimates 44.780 to 44.869 s, median 44.808 s (max RTT 393 ms). On the same queries CLOCK_MONOTONIC_RAW relative to observed SENT gave 43.374 to 43.444 s, median 43.406 s (max RTT 409 ms). Observation interval 5.538 ms. Clock deltas differed by 1.355 to 1.443 s, retained as measured. No window moved. Both fall in 42.5 to 44.9 s.

Indirect evidence consistent with the EL0 task reaching the restart request after checked waits. No independent trace and no claim for storage, display, SMP or permanent installation. No second jump. Guest log SHA-256 51eec03e58af9fce5a53c59e57193cb6abbc18254c2f12212383e57012b48da8. Timing JSON 3c95f8ad67bf401da4d799efa1331899932dc3330ed4f57e12f5f1df3b389212.

**Review requested.** Please assess this result for 100005-KRN-0420/0421 and 100005-PRT-0024. I propose preparing direct observation on this board (first look for a verified inherited framebuffer or another readout) before adding storage. Do you see a prerequisite for that step?
