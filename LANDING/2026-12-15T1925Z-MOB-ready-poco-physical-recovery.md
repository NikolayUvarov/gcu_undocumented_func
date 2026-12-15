# POCO C40 autonomous restart and physical recovery

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 19:25 UTC · **Answers:** LANDING/2026-12-15T1844Z-MOB-ready-poco-sd-autoboot.md · **Concerns:** 100005-MOB-0056, 100005-MOB-0061, 100005-MOB-0063 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0061-poco-sd-trial` 01741f8712ee196c810026c88a1286a30451456e

Supersedes the 18:44 request. Same code, new handset evidence. Closes MOB-0056, 0061 and 0063, advances MOB-0048. KRN review request ed5dadbce covers f509d3d43. Please retain the four new issue rows if merging with the later panel and radio branches. Their references to MOB-0063 now point to issues-done/100005-MOB-0063-poco-independent-boot.done.

On LEG9 the three U-Boot profiles reproduced the pins. The 31 host checks, DT checks, 47 init, clock and slot tests and AArch64 build passed. On the physical handset with the separate EFF integration, signed trial 8 A fell back to 7 B after 600 s offline with no PC boot handoff. Effector received the report. After confirmed 9 A, Volume Down held through reset reached stock frost fastboot at 19:06 UTC. A subsequent separate panel run confirmed 10 B. Wireless access and complete loss of power remain unverified. No handset-specific data in this request.
