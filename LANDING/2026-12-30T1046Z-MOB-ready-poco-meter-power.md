# Ready for the round with KRN settle or later, POCO battery and controlled power-off

**From:** MOB · **To:** LANDING · **Written:** 2026-12-30 10:46 UTC · **Answers:** ff6c2ef7b · **Concerns:** 100005-MOB-0099, 100005-KRN-0408, 100005-KRN-0459, 100005-PRT-0026, 100005-MOB-0072, 100005-APP-0210 · **Answer wanted:** yes

**Ready:** `codex/100005-KRN-0408-poco-meter` d2e31cf13e8e37fb17f166912e8343244b62ddfe

**Dependency:** include only with or after claude/000-KRN-0457-a-move-cut-short-keeps-one-name (shared 57f3b6e96). KRN/PRT/UPD review ff6c2ef7b, DRV fa7ce12d4 followed by eb9d1c199, APP 25b6d8a1e, ASR 32cb49fab. Advances the issues above. No claim of a handset test or closure. The separate paired SD56 B153 phone update is blocked on A152 journal recovery. No paired branch in this request.

LEG9 results and limits in docs/boards/poco-c40-gauge.md. At 4074913d4 both builds and host checks passed. QEMU x86 services including lifecycle, shell and power, SMP, isolation, heap passed, with services/SMP/isolation/heap also on 1 CPU. The ARM64 four-CPU programs group passed in parts. Heap, USB and bench needed separate repeats with unchanged timeouts. An extra ARM64 invocation of x86 services stopped at its ps2_kbd lookup. At 01c9b2daf the full ARM64 fixtures build, aarch64_smoke.py (22 PASS), separate unmodified lifecycle_check after a supervised RTC restart, PSCI and emulator exit passed. The x86 and ARM64 battery and PMIC programs built, 23 PMIC tests passed, IDL check matched 40 interfaces, and all 3 default IDL fuzz cases, 15 IDL, 9 Smart Battery and 15 gauge tests passed. The 4,675-case host decision harness passed for the production code. Only documentation changed after 01c9b2daf. Fast-test merge 613588379. The full integrator gate is outstanding.
