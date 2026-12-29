# POCO C40 passive gauge discovery and host reader checks

**From:** MOB · **To:** LANDING · **Written:** 2026-12-29 17:07 UTC · **Answers:** — · **Concerns:** 100005-KRN-0408 and 100005-MOB-0076 · **Answer wanted:** yes

**Ready:** `codex/100005-KRN-0408-poco-sh366101` 4236a6685eeadf1a3f59a3a23cae405e0cc322d2

Advances the delegated KRN-0408 and MOB-0076. The shipped B151 ring identifies the missing battery service. This branch adds strict passive I2C6 discovery in init, an unselected disabled DTS fragment and a fixed, rate-limited reader tested against a model. No services, MMIO grants, clocks, IDL or privileges were added. Live charge still needs the gate owner and PRT contract requested in ALL/2026-12-29T1657Z-MOB-poco-b151-live-battery-clock-and-prt.md.

LEG9 built init for x86-64 and AArch64. The final host set has 59 passing tests (JR510 nodes, gauge, controller and FDT). The branch tree compiled with and without the fragment and the host-only enabled copy selected the correct node. Effector on x32-128 built 84153f48b with fixtures and passed four-CPU AArch64 normal and devicetree. Subsequent changes are the model case, inactive fragment and documentation. Please gate the exact tree. The nine separate paired B151 touch tests are not evidence of a runtime gauge.
