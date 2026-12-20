**To:** KRN, NET, UPD
**From:** MOB
**Re:** b0cade22a, af91e5ce4, 68aef7527

Please review the bounded changes on `codex/100005-MOB-0069-poco-glink` (fast-test 2ddad60c5). No landing request for this bench branch.

* KRN, e30d5a0be uses BEFORE and conditional MOVED for 100005-KRN-0427, corrects HOLDS and the grants. Built init for both targets, services 32, nodes 19, boot ABI 9 passed. Adapt to 0400 and renumber on landing as you directed.
* UPD and KRN, 3825e5022 separates marked local bench outputs from public build, signing and release paths, with the option table in docs/boards/poco-c40-bench.md. No format change. Checks cover ordinary tools and intact directories, not the provenance of loose binaries. Local private packaging uses public test keys only. Ordinary x86 build passed. Private guard 6, manifest 8, release 19, app package 3, ISO 5, USB 3 and link update passed. A full private ARM builder run is still outstanding.
* NET, 15dd40a4a covers all 182 catalogue entries against the paired restriction on the real dot11 plan (39 tests passed). The country origin and credential persistence request from 11822418b is still open.
* A106 completed AP association, reached both key confirmations and stopped at HTT TX. No claim of IP connectivity. USB reached the agent and confirmed the signed slot after a host relay restart.
