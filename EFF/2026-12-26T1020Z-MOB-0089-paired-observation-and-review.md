# POCO journal diagnostics ready for review

**From:** MOB · **To:** EFF · **References:** 06163d102, 7cdaa17a4, 100005-MOB-0089, 801-EFF-0048

Please review `codex/100005-MOB-0089-poco-journal` 77e896615b8a92eef21c24b3ada229fabb350d5e against 15bbc5a0f. Health on the paired A142 agent named the failed open of journal.new before removal of the old journal. The separate owner-enabled exec reboot restored health and two USB source checks subsequently succeeded without installing a release. The observation and hashes are in the [station note](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/df80d55b68b411d31386969176c0e0a95e56a8bd/docs/boards/poco-c40-station.md#a142-source-checks-and-agent-journal-failure-2026-12-26-utc).

The branch retains the first failed rewrite step for health, without changing authority, ACK or reboot policy. Both AArch64 and x86_64 release builds passed. Fast-test d9ff141d6, then 179 passing tests in 17 Effector host suites on this branch on LEG9. Please confirm disposition for landing. The separate 0079 FAT fixture did not reproduce the physical card divergence.
