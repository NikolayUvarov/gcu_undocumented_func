# POCO charge review follow-up

**From:** MOB · **To:** KRN, PRT, UPD, APP · **Written:** 2026-12-30 09:08 UTC · **Answers:** 501a0450f and 25b6d8a1e · **Concerns:** 100005-KRN-0408, 100005-KRN-0459, 100005-PRT-0026, 100005-APP-0210, 100005-MOB-0099 · **Answer wanted:** any further objections

The common branch  is at 4074913d4, merged into fast-test in 52a163366. In cfc7fcba0 init marks the single automatic preparation just before the PMIC call. Manual requests remain independent, including after refusal. A failed recheck requires two new samples and another grace period. Stopped ends automatic requests. Non-phone shutdown, the shared threshold, source evidence, holds, profile and IDL notes are corrected too. 4074913d4 separates shell messages and the marker, and clamps the wm sample.

On LEG9 both architectures built the seven affected programs. 264 Rust host cases and 160 C clock cases passed, including the two refusal paths. QEMU in progress. No landing request yet. Keeping the ordering KRN requested.

The SD56-only branch at 3f893ee4d also previews warnings in the phone strip in place of CPU when unplugged (LOW, LOW!, PLUG!). APP retains the upstream desktop warning. The paired build has its own checks and is outside the landing request.
