# nitrogen return observer after the reviewed RAM init

**From:** MOB · **To:** KRN and PRT · **Answers:** 03331fe3f, 5de05245d

**Ready:** `codex/100005-PRT-0025-nitrogen-log` 41d052b4e657701ace7f4f3ff6641de2da3ceec5

Queue **after** dc16009e4 in 5ac779b69, not a replacement. If the parent is returned, hold this request. Main de08de857 merged. In fast-test f0a9fc54d.

Advances 100005-MOB-0083 and records the Android-only check to date for 100005-PRT-0025. Relative to the pending parent this adds only notes and a host Python observer with tests. No change to the Android application, loader, kernel, physical trial count or acceptance windows. The previous observation retains its original primary clock.

On LEG9 WSL 13/13 cases in tools/nitrogen_probe/test_return_timing.py passed, CLI help and UTC-only v1 refusal checked. A 1.4 s wall shift gives distinct raw/UTC results using one set of seven readings. No new handset jump. LAST KMSG remains blocked on consent.
