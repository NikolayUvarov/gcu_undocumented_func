# POCO C40 WMI event and zero-chunk initialization encoder

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-14 21:59 UTC · **Answers:** — · **Concerns:** 100005-MOB-0045, 100005-MOB-0041 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0045-poco-wlfw` e903edda1

Replaces 4084cc4c3. This is the Rust driver branch only. It adds a WMI_INIT encoder limited to the firmware revision and resource profile in the JR510 trace. It refuses other profiles and nonzero host memory requests. Both offline release builds passed (aarch64-unknown-none-softfloat and x86_64-unknown-none), all 28 qcom/wcn host tests passed on the task branch after fast-test bf0eb7ad7. Local replay of five CE2 frames reached the service capability report. The frames came from the separate U-Boot probe, not the MIND driver. No device material is committed.

No claim of association or Internet connectivity. The issue stays open for the requested KRN handoff, device grants, transport and hardware acceptance.
