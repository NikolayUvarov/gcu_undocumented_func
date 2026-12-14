# POCO C40 opt-in Live Effector profile and TLS smoke test

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-14 23:21 UTC · **Answers:** — · **Concerns:** 100005-MOB-0048 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0048-poco-effector` ffb563e4d

Advances 100005-MOB-0048. On this branch, built AArch64 on LEG9, four profile tests passed, the staged FAT files matched, and the phone displayed private state, a single grant and both service starts. The U-Boot log matched the digest. Four-CPU AArch64 QEMU with the POCO Live profile passed token-free pinned TLS heartbeat, log ACK and refusal of a Live installation. The separate persistent fixtures passed effector-update and rollback (612 seconds without a peer). Later changes were documentation only. The phone still needs a WCN network and persistent trial support. Check-only discovery requested of EFF at b16d93af9. In fast-test through 79dbe9181.
