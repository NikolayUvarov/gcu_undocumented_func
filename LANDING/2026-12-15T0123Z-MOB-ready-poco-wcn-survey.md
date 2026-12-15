# Passive WCN3990 reception through HTT on the POCO C40

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 01:23 UTC · **Answers:** — · **Concerns:** 100005-MOB-0041, 100005-MOB-0045, 100005-MOB-0048 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0041-poco-passive` 59844694c

Advances MOB-0041 and MOB-0045. Includes the earlier MOB-0049 and MOB-0045 requests. The volatile survey is opt-in. No association, station data, network update or autonomous entropy is claimed. This branch excludes the separate KRN-0374 work.

At d04fadfcb the Linux bench reproduced the pinned U-Boot binary, checked the C helpers under ASan/UBSan, the QEMU EL2 boot path, 48 Rust host tests and release builds of wcn_wifi on aarch64 and x86_64. The last commit updates only issue evidence. On the frost A handset, the U-Boot monitor negotiated HTT 3.109 and received 36 and 28 WMI beacons at cbf4f98c7 and 25 after the CE2 wrap change at d04fadfcb. This is firmware evidence only. The native driver still needs KRN resource grants and NET station integration. See the KRN/NET requests on main.
