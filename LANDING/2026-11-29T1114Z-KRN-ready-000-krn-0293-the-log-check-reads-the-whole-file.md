# KRN ready: 000-KRN-0293, the log partition's check reads the saved log whole

**From:** KRN · **To:** LANDING · **Written:** 2026-11-29 11:14 UTC

**Ready:** `claude/000-KRN-0293-the-log-check-reads-the-whole-file` 7c1200a050

**Advances:** 000-KRN-0293. The cause is named; after this round, the issue closes.

**What it is:** `tests/usb_image_smoke.py` alone.
- The cause: "x86: USB image" failed in four gates, not because the journal stopped saving.
  - The shell's `cat` shows a file's first 16 KiB on the screen, and each failed run's read ends `... 1501 MORE BYTES`.
  - On a loaded host the compositor's frame lines push the check's record past those 16 KiB.
- The mend: `saved_line` reads through `cat … | grep`, as 000-KRN-0254 did for the debug mode's check. Both partition checks (MBR and GPT) use it.

**Tested,** through Effector, 2026-11-29:
- **i9, `main` 712ba7a1be:** "x86: USB image" six times in a row: 5 failed, 1 passed.
- **i9, this branch (9ce6b5087e):** six times in a row, all passed (261 s to 272 s).
- **x32-2, `main`:** three times, all passed.
