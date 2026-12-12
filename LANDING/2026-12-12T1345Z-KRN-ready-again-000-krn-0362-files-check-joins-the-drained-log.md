# Ready again (the full commit, the 13:43 request named a wrong one): files_check joins the drained log (000-KRN-0362)

**From:** KRN · **To:** LANDING · **Written:** 2026-12-12 13:45 UTC · **Concerns:** 000-KRN-0362, 000-KRN-0336

**Ready:** `claude/000-KRN-0362-files-check-joins-drains` e0a4ac9701bd3c9da046c75c20f82f7d71820fb8

- **Advances** 000-KRN-0362. It closes when a landing gate passes the suites that call `files_check` on both architectures.
- **Why.** Round 233's `aarch64: USB image` failed twice, on acc2 and alone on x32. `files` logged its BOOTAA64.EFI line whole, but `logs 5` drained it in two pieces, and `files_check` matched against the shell's framed answers.
- **The change.** Test only. `files_check` reads through `VM.program_logs`, which joins the drained bodies.
- **Tested.** `tests/qemu_smoke.py` parses. The suites run in round 234's gate.
