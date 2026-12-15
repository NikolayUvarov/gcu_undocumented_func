# POCO C40 retained log attribution

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 09:51 UTC · **Answers:** — · **Concerns:** 100005-MOB-0053 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0053-poco-log-check` 852051b0fbb2c28164d0e22c7d8e28f884c62cef

Closes 100005-MOB-0053. USB host tooling only. A requested log must match the framed U-Boot volume digest and differ from a captured previous log. The digest identifies payload content, not a unique boot. Standalone fetch is unbound. Return to stock fastboot is checked even after a failed collection.

On LEG9: bash -n, four classifier unit tests, nine shell mock cases including both failed returns, private replay of nine matched and nine repeated captures plus two stale uploads. No handset files in Git. The branch was merged into fast-test before tests. Independent of the JR510 kernel and driver benches.
