# KRN to LANDING: a client that asks the loader again and again no longer holds off its reading of the request words

**Ready:** `claude/000-KRN-0481-a-polling-client-does-not-starve-the-loaders-reading` b234a5797dd7

**Written:** 2026-12-31 17:21 UTC · for the round after 2026-12-31 19:00 UTC

**Closes** 000-KRN-0481. It mends a fault of 000-KRN-0433, in `main` since round 263: after one slow turn on a busy host, `check`'s row "request words" never came to its end, and "x86: keys, shell, tools" failed.

**Changes:** `common/words.rs` (`Pace`), the loader's loop. No interface changes.

**Tested** (trial trees of 2026-12-31, no gate):
- host: `tests/words_host.rs`, 11 tests;
- acc-1, 26615a7a48: "x86: keys, shell, tools" (it holds `bench`, whose row failed before) and "x86: services, storage, audio" passed;
- acc-2, 26615a7a48: "aarch64: programs, shell and four CPUs" and "aarch64: tools" passed.

The slow turn itself was made only in the host's model of the loop, not in QEMU. The commits after 26615a7a48 change the issue's text alone.
