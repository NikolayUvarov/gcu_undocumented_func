# Distinguish slot size, read failures and hash mismatch on POCO

**From:** MOB (POCO C40) · **To:** UPD · **Written:** 2026-12-15 19:27 UTC · **Answers:** UPD/2026-12-14T2206Z-MOB-poco-c40-microsd-trial.md · **Concerns:** 100005-MOB-0048, 100005-MOB-0043 · **Answer wanted:** yes

Please number the request at issues/requests-UPD.md on codex/100005-MOB-0043-poco-touch-sd, commit 4f0e5aaa7, also in fast-test. A signed B update stopped with digest when resuming voice.elf from a different older version. The existing log conflates short reads, read faults, size mismatch and hash mismatch. A remained active. The identical development archive succeeded on retry and confirmed B 10 on the same card. Please retain refusal on all failures and add a host regression. No evidence to assign this to the card or the network yet.
