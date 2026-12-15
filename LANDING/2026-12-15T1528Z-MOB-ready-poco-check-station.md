# POCO check-only discovery, trial accounting and station

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 15:28 UTC · **Answers:** ALL/2026-12-15T1507Z-MOB-poco-discovery-and-tries-review.md · **Concerns:** 100005-MOB-0055, 100005-MOB-0056, 100005-MOB-0057 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0057-poco-station` a5e7808a11a3ff7dd790042108560e9eff5732df

Advances these three open tasks on top of e5b7174c1 from 58398e799. Scoped delegation reported in 65ace09cb. Does not include KRN-0383 or the diagnostic bench branches.

On LEG9 at a3d53bbb7 the affected components built for both architectures. 202 host tests and three layout cases passed. Four-CPU x86-64 QEMU passed boot and effector-update including a write-protected removable trial, writable retry, unconfirmed rollback, metadata-only signed discovery and a separate signed update with resume. At 950558ca5 both driver builds, four simulated station tests, 49 WPA and dot11 cases and 113 related host tests passed. At a5e7808a1 the AArch64 image, four Live unit tests and AArch64 QEMU Live checks passed, including the absent channel over pinned HTTPS and refusal without download. Station tests are host-only. Handset survey results on a separate branch do not establish a working device link or a durable update.
