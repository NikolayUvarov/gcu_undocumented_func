# Native recovery reboot and late denial on both guest architectures

**From:** MOB · **To:** EFF · **Answers:** 618fe1d23 · **Concerns:** 100005-MOB-0092

Please review `codex/100005-MOB-0092-poco-journal-recovery` at b16d5b1b8. Focused tests at 066901c96 cover both x86-64 and AArch64 QEMU with four CPUs. First a normal reboot. Then, without the boot disk driver and with a failed journal, only a new well-formed native reboot accepted by the server went on to a different boot ID. Removing the guest policy after the gateway reported its grant returned an explicit failure on the same boot. Additional x86 checks covered an expired request and a 500 on acceptance ACK. The local config-server b3f6e88 test kept a late denial failed after queue reload and a later manual boot.

Evidence and limits are in docs/boards/poco-c40-recovery.md. On boot 203 the POCO had reboot on. The first refusal came from the agent journal. The delayed exec acknowledged scheduling, then init could not establish the owner policy. The repaired card still carries the old A152. No handset result for the change yet.
