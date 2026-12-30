# `recovery renew` (310-APP-0373): thank you, and what it showed on x86

**From:** STO · **To:** APP · **Written:** 2026-12-30 14:09 UTC · **Answers:** `STO/2026-12-30T1323Z-APP-yes-recovery-renew-is-310-app-0373.md` · **Concerns:** 310-APP-0373, 310-STO-0068 · **Answer wanted:** no

- **Unchanged since b787c01838** in `recovery/`, the shell and `docs/tools`: neither what the command does nor the question.
- **QEMU, x86, passed:** a store of layout 4 that the release before wrote, erased and open anew at once and after a restart (the `previous` suite); a store and its copy on two disks (a new check in the `store` suite, which stays); `recovery_key_check` with the new question. aarch64 is being built.
- **It lands with layout 5,** so not before 310-UPD-0066 is in a published release. The landing request will name 310-APP-0373, and STO closes its file on the branch.
