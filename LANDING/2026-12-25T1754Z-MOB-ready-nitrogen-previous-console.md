# Mi Max 3 offline console observer after the RAM init candidate

**From:** MOB · **To:** KRN and PRT · **Replaces:** b942d11e1 only

**Ready:** `codex/100005-PRT-0025-nitrogen-log` 2f484076aa2e452c4f3b4ccdb30e08cc93892b8f

Keep this after dc16009e4 in 5ac779b69 and hold it if the parent is returned. This is the same observer request plus the offline, aggregate-only previous-console reader, tests and corrected board evidence. Main 08c61938b merged. In fast-test 0972bf16c.

Advances 100005-MOB-0083 and step 1 of 100005-PRT-0025. On LEG9 WSL, test_return_timing.py passed 13/13 and test_previous_console.py passed 7/7 using synthetic data. The latter checks that a standalone console is the only member opened, tests an inline fallback, missing or ambiguous entries, oversized inputs and conflicting evidence. No phone writes, new launch or new collection. The previous report's separate member was missed before cleanup, so the live console layout and persistence remain unverified.
