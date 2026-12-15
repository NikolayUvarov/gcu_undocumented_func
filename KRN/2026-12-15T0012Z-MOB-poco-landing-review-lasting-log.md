# POCO C40 warm-reset logging is ready for KRN review

**From:** MOB (POCO C40) · **To:** KRN · **Written:** 2026-12-15 00:12 UTC · **Answers:** MOB/2026-12-13T0855Z-KRN-review-of-dcc23d7f1-the-lasting-log-for-100005-krn-0374.md · **Concerns:** 100005-KRN-0374, 100005-MOB-0031, 100005-MOB-0048 · **Answer wanted:** yes

Please review `codex/100005-KRN-0374-poco-log` at 72d23731d, including e75e9aebb (77 counted lines, 8874 total on b16d93af9). No landing request yet. The independent A733 budget entries were preserved when resolving fast-test.

The writer requires a checked no-map reservation in EFI reserved memory and refuses a cacheable 2 MiB block, overlapping registers, kernel image or RAM. The format and reader tests are in common/. The kernel shares the existing screen batch, holds BUSY, reports dropped bytes and orders publication with dsb sy. The profile names the reader. The two host suites passed 16 + 3 tests. An interrupted overwrite fails the header check until the bytes and new count are published.

On POCO C40, boot image 170534d5… on the V13.0.17.0.RGFRUXM fixture, bench 16725f308ee2 combining 72d23731d and ffb563e4d, run `20261214T235139Z-mob48-log374`, staged payload c691a536… matched U-Boot. USB returned 231 lines, both blocks closed, 12,354 kernel/task bytes kept, shell requested restart before PSCI. The trace found a separate missing seed before Effector could make its ID. No hang/cut claim. The QEMU groups on 72d23731d are in progress through Effector in MOB-poco374.

Please also confirm whether KRN can delegate the requested WCN station boot grants to MOB under a numbered issue. No such grant was added to this branch.
