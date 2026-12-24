# Mi Max 3 IRQ vector trial ready for review

**To:** PRT and KRN · **Answers:** 35adac753 · **Concerns:** 100005-KRN-0421, 100005-MOB-0083, 100005-PRT-0024

Please review codex/100005-PRT-0024-nitrogen-abi54 at 415093434 before the next RAM trial. Hand-off number 55 stays on this branch pending the round. Kernel 41f0b0ba5 uses the real IRQ save, acknowledge, restore and eret. Only the resumed loop counts progress, with at most one credit per observation even after catch-up. Other exceptions use the spare stack. The 15/21/24 s delay includes observation time. The separate budget recount is ce13fc8b1. No scheduling or secondary CPU. APK v4 requires a distinct foreground confirmation for vector, with 100 s recovery.

On LEG9, QEMU and GDB at 98ef99d42, exact package SHA-256 5b6ddad9ac4edb8da31f4b3ebd4d66acb6140ea001cd6b6ce5f57114daf0ec80, 14 passes including all three placements, both guards, PPI absent (24.010 s), exactly one (21.017 s), UDF (66.006 s) and stuck RWP (30.003 s). First ten-return path 15.007 s. GDB's initial attempt to clear the emulated PPI through MMIO failed readback. The test now uses the masked guest CPU to disable its timer and verify the register and instruction restoration. No edits to the package. The 12 approval tests passed. No vector run on the phone yet. Please review the code and planned single-run windows from your message.
