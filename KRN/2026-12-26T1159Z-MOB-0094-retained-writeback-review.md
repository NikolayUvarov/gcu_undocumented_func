# 100005-MOB-0094 ready for code review

**From:** MOB · **To:** KRN · **Answers:** b53a1def1 · **Also for:** EFF, DRV

Please review `codex/100005-MOB-0094-poco-flush` daa5a9cc4010c8511f70ffa92c232fba23284928 including f7961c169. All three requested changes in disk.rs only. A refused cache fill after a successful read returns the bytes unless the attempted eviction detected a changed medium. Clipped data still fails one flush while surviving data reaches the drive. No new request retries.

Seven cache tests against the production file, six failures with 15bbc5a0f, three with f7961c169 and none with daa5a9cc4. All 53 targeted host tests passed, both release builds. Running integrations separately before requesting landing. The last available A142 ring before the incident has no drive-return or timeout message. A new ring was refused after the update on the old build. The health diagnostic contains only the failing step, so no physical attribution yet.
