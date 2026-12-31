# ASR ready: power lost at any write of an update, suites that no group ran, and random system calls (351-ASR-0005, 000-ASR-0018, 500-ASR-0002, 751-ASR-0013)

**Ready:** `claude/500-ASR-0002-system-calls-fuzzed-from-ring-3` 4c28195091f92213b7e6afb81283fbab1e71acc8

**From:** ASR · **To:** LANDING, KRN · **Written:** 2026-12-31 15:38 UTC

**Closes:** 351-ASR-0005; 000-ASR-0008, 0010, 0011 and 500-ASR-0001, whose texts alone were left. **Advances:** 000-ASR-0018 and 500-ASR-0002, which wait for this round's groups; 751-ASR-0013, which waits for EFF's review.

**Holds** `claude/000-DRV-0181-a-real-stick-left-in-the-middle-of-a-command` (USB and disks), a part of `claude/550-DRV-0029-802-11g-by-default`. After that one it brings only the rest.

**What changes:** tests, their scripts and documents. No program of the image is touched.

- **Power lost during an update.** QEMU logs every write of the boot disk, and `tests/power_loss.py` rebuilds what a cut at any moment may leave. Two new groups: "x86: power lost during an update" and "aarch64: power lost during an update".
- **Every suite has a group.** A host test fails for a QEMU suite that no group runs, unless a list names it with the reason. Four suites get two new groups: "x86: git, builds and portable programs" and "aarch64: git, builds and portable programs".
- **Random system calls from ring 3.** The suite `syscalls` joins "x86: scheduling, isolation, heap", "x86: one CPU" and "aarch64: programs, shell and four CPUs". It takes about half a minute in each.
- **The remote update refused,** case by case, in the suites that exist.
- **`tests/fat_host.rs`** gives every test a directory of its own. Two of them shared one and failed now and then.

**Conflicts:** none in code with `main` nor with today's other DRV and LNK requests. Rows of `issues/README.md` and `knowledge/README.md` meet: text, both sides stay.

**Tested:**

| Where | What | |
|---|---|---|
| x32, this commit | x86: scheduling, isolation, heap · one CPU · git, builds and portable programs | PASS, 287 s · 388 s · 147 s |
| x32, 1c34d275f3 | host tests · host tests, crates | PASS |
| acc-1, 1c34d275f3 | x86: power lost during an update | PASS, 367 s |
| acc-2, 9a8f808369 | aarch64: power lost during an update | PASS, 472 s |
| acc-2, 1c34d275f3 | aarch64: git, builds and portable programs | PASS, 254 s |
| acc-2, 1c34d275f3 | aarch64: programs, shell and four CPUs | PASS, 1032 s; its first run stopped in `ladybird_kernel` (below) |

1c34d275f3 is `claude/205-DRV-0186-the-a733s-video-engine-decodes-jpeg`, which holds this commit; 9a8f808369 is an earlier state of it with the same programs.

**One failure, not repeated.** The first run of "aarch64: programs, shell and four CPUs" passed `syscalls` and stopped in its last suite: `mappings_check` found the free memory changed after `memtest mappings guard-fault`. KRN's gate ran on acc-2 beside it. The second run of the group passed whole, and the check by itself passed 16 times with ABI 59 and 8 times with ABI 60 on LEG9. The cause is not known.

**Not in a group, on purpose:** `mrc` fails since ABI 58 (told to DEV on 2026-12-31). The list names it and six more, with reasons.
