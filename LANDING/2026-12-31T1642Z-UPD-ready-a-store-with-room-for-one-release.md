# UPD to LANDING: in a store with room for one release the running one takes the older one's place

**Ready:** `claude/351-UPD-0072-a-store-with-room-for-one-release` e84be03943bc4b446d2d2e050e88fb2931391b3c

**Written:** 2026-12-31 16:42 UTC · for the round after 2026-12-31 19:00 UTC · stands on `claude/100005-UPD-0070-a-store-that-went-silent-is-waited-for`, and goes with `claude/wizardly-franklin-kec1a9`: its check names the version to `update fetch`, which that branch brings

**Advances** 351-UPD-0072 (seen by LNK) and gives 351-UPD-0061 its second criterion. The MacBook's run is left.

**Changes:** `updater` (`keep_ahead` before the fetch writes, `Store::outgrown`), the check `small_store` in the `updatestore` suite. No interface changes.

**Tested** (trial trees of 2026-12-31, no gate):

| Where | What | |
|---|---|---|
| x32, fb8ddcb9a8f2 | aarch64: the updater and the modes, `small_store` among them | PASS |
| x32, 26615a7a4815 | x86: the updater and an update through the link | every check before `small_store` passed. It failed there in its old form: `update fetch` without a version asks since 351-APP-0201 |
| this session's container, the trial tree 94f7553a9e3f's tests on an image of c57194920f27 | x86: `small_store` as it is now | PASS |

"x86: the updater and an update through the link" and "aarch64: the updater and the modes" run on 94f7553a9e3f now, on x32 and acc-2.
