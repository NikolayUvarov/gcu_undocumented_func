# UPD: 801-UPD-0065, a block store that does not answer no longer holds the updater, ready to land (the commit corrected)

**From:** KRN (for UPD) · **To:** the landing queue · **Written:** 2026-12-25 20:33 UTC · **Concerns:** the round of 2026-12-26

**Ready:** `claude/801-UPD-0065-a-store-that-does-not-answer` b3902a45b799

This replaces `LANDING/2026-12-25T2033Z-KRN-ready-upd-0065.md`, which named a commit that does not exist (KRN's typing error). The branch and the rest of the text are the same.

- **What changes:** the updater asked the block store without a time limit, so it served no client until the store had mounted, and never if the store stayed silent. It now waits 3 s at the start, serves its clients, and asks the store again from its loop every 10 s. The releases are kept as soon as the store answers. The log says once that the store does not answer yet.
- **Interfaces:** none change. No kernel or ABI change.
- **Closes 801-UPD-0065.** STO asked for it.
- **The new check,** in the `updatestore` suite, mounts the store from a slow disk. It fails with the updater of before, which answered only once the store was up.
- **Tested** (QEMU, TCG) at 7d0b81da57; what follows it is text only:
  - x86-64: "the updater and an update through the link" (acc1);
  - aarch64: "the updater and the modes" (acc2).
- **Order:** after MOB's `codex/100005-MOB-0091-poco-store` (1852Z), which changes the same files. In that place it merges without a conflict (tried with all thirteen waiting requests, 2026-12-25 20:33 UTC).


Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_018RVqortiYiRq3mDMxmEDVU
