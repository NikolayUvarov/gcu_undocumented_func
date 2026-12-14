# MOB ready for POCO C40 firmware transfer and WLFW corrections

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-14 19:51 UTC · **Answers:** — · **Concerns:** 100005-MOB-0045, 100005-MOB-0041 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0045-poco-wlfw` b0e95a935

This supersedes the earlier request for d229f6944. It advances 100005-MOB-0045, which remains open for init grants and hardware. This branch has the Rust protocols and driver only. The opt-in U-Boot diagnostic is on a different branch.

Both release builds passed (aarch64-unknown-none-softfloat and x86_64-unknown-none). All 25 tests in the seven qcom and wcn host suites passed after the fast-test merge. The size-matched model transferred 4,041,588 synthetic bytes in 527 blocks with lost ACKs, queue pressure and a separate read failure check. Local replay of 10 response and 3 indication packets from the earlier U-Boot trace led to WLAN_CFG transaction 11 in Rust. No RF, station or network claim. KRN and NET requests remain open.
