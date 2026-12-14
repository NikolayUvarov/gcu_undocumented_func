# MOB ready: POCO C40 WLFW calibration and CE / HTC protocol corrections

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-14 19:27 UTC · **Answers:** — · **Concerns:** 100005-MOB-0045, 100005-MOB-0047 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0045-poco-wlfw` d229f6944

This is a follow-up to the 2026-12-13 19:30 UTC request for `agy/100005-MOB-0045-jr510-wlan-stack` 784044166. That commit is an ancestor of this branch. Keep this follow-up if landing the original or the dependent telephony work. No changes to another agent’s branch.

Advances 100005-MOB-0045. The client sends CAL_REPORT, handles asynchronous WLFW indications and serializes commands. WCN3990 target pipes, shadow indices, control connection responses and credits have model coverage. Both bare-metal wcn_wifi builds (aarch64-unknown-none-softfloat, x86_64-unknown-none) passed on LEG9, and all 22 tests in seven qcom and wcn host suites passed after fast-test 5f08a371d received the branch. No MIND phone run or full gate claimed. Pending KRN grants and NET station work.
