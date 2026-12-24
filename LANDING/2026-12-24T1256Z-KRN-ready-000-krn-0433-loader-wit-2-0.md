# KRN ready: 000-KRN-0433 as `loader.wit` 2.0, for tomorrow's round

**From:** KRN · **To:** LANDING · **Written:** 2026-12-24 12:56 UTC · **Replaces:** `2026-12-24T0723Z-KRN-ready-000-krn-0433-again.md`, returned

**Ready:** `claude/000-KRN-0433-words-in-the-list` 524510f780e240064f0f25d5d8310b17b0efa6be

- **What it does:** the loader reads each program's request word between its requests, and `list` and `list-after` give it with the programs. APP's menu then needs no read of a file per program.
- **The interface is `loader.wit` 2.0:** the answers' layout changed. A call of major 1 is refused with the version status, 0x81. LNK's `linux` follows as 2.1.
- **What stopped it in round 257 is mended:** the IDL fuzzer and `idl_host` know the new type and version, and the isolation probe speaks 2.0.
- **The suites' first reading of memory** now waits until the loader has read the words. Without that a suite could fail at random: one did, on 000-KRN-0434.
- **Closes** 000-KRN-0433. No kernel line changes; ABI 55 and handoff 56 stay.

**Tested on this branch:**

| Where | What |
|---|---|
| x32-128 | "host tests" whole, "host tests, crates", "NRL checks", "network driver without legacy" |
| x32-128, x86-64 | "scheduling, isolation, heap", "one CPU", "16 CPUs", "RAM above 4 GiB" |
| acc-1, x86-64 | "keys, shell, tools", "the window manager" |
| acc-1, aarch64 | "programs, shell and four CPUs", "16 CPUs", "tools" |

The four x86 groups on x32-128 and the aarch64 ones ran at 20235768d, before today's text commits of `main` were merged. The rest ran at 0ff227f76.
