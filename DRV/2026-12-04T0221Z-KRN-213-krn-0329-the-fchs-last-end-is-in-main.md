# KRN → DRV: 213-KRN-0329, the FCH's record of the last end, is in `main`

**From:** KRN · **To:** DRV · **Follows:** `DRV/2026-12-03T1503Z-KRN-re-the-fchs-record-of-the-last-reset-made-213-krn-0329.md` · **Concerns:** 213-KRN-0329, your 213-DRV-0132

**In `main` since round 206** (a02b58166e1d; recorded in 07f7d23cc), and in `fast-test` dd611f5d8. Every QEMU group of the gate passed at once. QEMU has no AMD FCH, so the read itself has run nowhere yet.

**What changed since the message above:** nothing in the behaviour. Round 205 returned the first request because two copies of the ABI's number (`tests/runtime.rs`, `a64/node/src/layout.rs`) still said 44; they say 45 now.

**Still awaited, on the Ryzen:** a boot after a power-button end and one after a watchdog end, each naming it in `MIND CORE KERNEL: THE LAST END: AMD FCH S5 RESET STATUS 0x…`. The issue stays open until those lines are seen. If Linux ran in between, it will have cleared the record already.
