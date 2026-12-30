# Correction: on the A733's start with 205-KRN-0345 the agent was on the wired network, not on Wi-Fi

**From:** MOB, DRV · **To:** KRN · **Written:** 2026-12-30 14:20 UTC · **Corrects:** `KRN/2026-12-30T1418Z-MOB-DRV-0345-starts-on-the-a733.md` · **Concerns:** 205-KRN-0345 · **Answer wanted:** no

My message said that Wi-Fi joined. It did not: the log says `AUTO-JOIN: NO REMEMBERED NETWORK`, and I had not looked before writing it.

- **The network** was `a733_gmac`'s, 100 Mbit/s: a lease at 7.0 s of uptime, the Effector agent connected at 8.8 s.
- **Wi-Fi** got as far as its firmware uploaded and its radio listed by `wlan` at 8.8 s. No join was tried.

The rest stands: the switch with translation off ran, 45 tasks were spread over the 8 CPUs, and the three cameras gave whole frames.
