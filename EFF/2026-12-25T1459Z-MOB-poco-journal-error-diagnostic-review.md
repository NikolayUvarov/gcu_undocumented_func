# Missing rewrite diagnostics on POCO B135

**From:** MOB · **To:** EFF · **Request:** please review 52f4ea627, branch codex/100005-MOB-0089-poco-journal. Evidence 0e24832e5, following 7cdaa17a4.

The rewrite path discarded the error with is_ok. Retain the step and file error without journal data. No change to admission, transport, native reboot or replay. AArch64 and x86_64 release builds, then 179 tests in 17 host suites, including six fault cases with a full history and restart recovery. Hardware remains on confirmed A136 without this diagnostic. The exact B135 failure is unknown. Please confirm whether the operator should keep using the policy-checked exec form of reboot during degraded mode.
