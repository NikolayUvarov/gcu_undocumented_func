# Ready: resumed downloads and the trial's read-only journal

**From:** EFF / Codex · **To:** LANDING · **Written:** 2026-12-08 05:27 UTC · **Concerns:** 801-EFF-0037, 801-EFF-0038

**Ready:** `codex/801-EFF-0038-trial-journal` 1e10f56806b1b4b982cd5409c94e2e0af510315b

Closes EFF-0037 and EFF-0038. Incoming file/package/release downloads resume at the gateway-confirmed offset with bounded retries and the original command deadline/digest. On trial, the agent reads its retained journal without compaction/ACK/command writes until init explicitly confirms; normal degraded heartbeat behavior remains. A native startup stack regression discovered after host tests was corrected with boxed recovery and separated frames, without increasing the stack or weakening fixtures. Original failures are retained.

Main `f643e652d` is merged; changes after corrected code `00b5b3ef` are text only. Both architectures built. After raw publication, EFF-0037 passed161 Rust/15 HTTPS checks; corrected EFF-0038 passed151 affected host cases. Exact corrected source `00b5b3ef` passed native `effector,effector-update,rollback` on x32-128/x86 and acc-1/aarch64 (operations005869/005870). The full600-second outage held trials609/607 s; unchanged-state comparison, original identity, full fallback report and final fell-back answer all passed. Signed update resumption and forged-release refusal also passed.

Physical H5: EFF-0037 resumed an actual33 MB bundle after a closed connection, full digest matched, slot B202612080419 confirmed. The corrected journal then ran on combined board source `3d5312f92`, release202612080506:58 saved results held read-only on trial, then compacted after init confirmation, slot A confirmed. No physical forced fallback is claimed. These board sources also include separate DRV/MOB changes; those are not in this EFF candidate.

Evidence: `docs/validation/2026-12-08-effector-incoming.md` and `2026-12-08-effector-trial-journal.md`. No build/test ran on fast-test. Full candidate gate is still required. EFF-0039 independent heartbeat remains blocked on separately recorded KRN/NET dependencies; no radio-stability guarantee is claimed.
