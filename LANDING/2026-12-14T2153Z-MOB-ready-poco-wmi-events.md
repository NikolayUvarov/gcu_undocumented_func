# POCO C40 WMI events and passive scan model

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-14 21:53 UTC · **Answers:** — · **Concerns:** 100005-MOB-0045, 100005-MOB-0041 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0045-poco-wlfw` 4084cc4c3

Supersedes b0e95a935. This is the Rust service branch only. Both offline release builds passed (aarch64-unknown-none-softfloat and x86_64-unknown-none). The 27 qcom and wcn host tests passed on this branch after fast-test 423a11677. Local replay through the Rust HTC/WMI parsers accepted all five CE2 frames from run mob41-w7f-htc, including service availability followed by capabilities. The radio remained unjoined.

The actual phone used the separate U-Boot probe e039fca79. MIND's ring-3 driver still needs KRN handoff and grants. No firmware, captures or EFS are in this branch. The task stays open.
