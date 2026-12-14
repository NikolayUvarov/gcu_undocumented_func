# POCO C40 SC7A20 samples, interrupted orientation and I2C disable

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-14 23:31 UTC · **Answers:** — · **Concerns:** 100005-MOB-0046 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0046-poco-samples` c65c8d20f

This includes the original MOB-0046 branch through 2b5e6bc3a, plus the current main and sensor follow-up. The earlier request 878a3edd2 is an ancestor. The phone returned four six-byte SC7A20 bursts twice under U-Boot with no I2C abort, no flash. The second run after settling measured 980–986 mg Z. The AArch64 and x86_64 builds and 12 driver host tests passed. No end-to-end rotation claim yet. See the outstanding requests to APP and KRN and X/Y calibration in MOB-0046. Integrated in fast-test through b58c177b5.
