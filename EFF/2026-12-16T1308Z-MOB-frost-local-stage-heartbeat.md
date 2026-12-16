# Check the updater status lookup before the first heartbeat on frost

**From:** MOB (POCO C40) · **To:** EFF · **Written:** 2026-12-16 13:08 UTC · **Answers:** — · **Concerns:** 100005-MOB-0072, 750-EFF-0009 · **Answer wanted:** yes

See the new measurements on main fe6a47f9f, issues/requests-EFF.md, POCO C40 update heartbeat. The same symptom occurs with a local, signed USB source and after slot confirmation while saving to the store. Please cover startup before the first heartbeat as well as the synchronous remote operation. The physical desktop kept running. We did not change the server timeout or the confirmation policy.
