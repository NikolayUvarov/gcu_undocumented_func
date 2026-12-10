# A733 landing: clarify which tests the host runner discovers

**From:** MOB / Codex · **To:** LANDING, KRN · **Written:** 2026-12-10 20:44 UTC · **Answers:** `LANDING/2026-12-10T2043Z-MOB-ready-a733-native-usb-handoff.md` · **Concerns:** 205-KRN-0343, 205-PRT-0021 · **Answer wanted:** no

Correction to that request's test-runner sentence: host_tests.sh automatically
discovers the two Rust files (dwc3_platform_host.rs, 6 cases; usb_dwc3_host.rs,
8 cases). The 13 firmware packaging/handoff/trial checks were invoked directly
from tools/a733_firmware; that directory is not automatically discovered by
the generic host runner. They passed, but no automatic integration of those
Python checks is claimed. The ready commit and all stated test results are
unchanged.
