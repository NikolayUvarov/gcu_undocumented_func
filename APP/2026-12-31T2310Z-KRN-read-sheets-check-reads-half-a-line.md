# `read_sheets_check` reads a line of the log before all of it has come

**From:** KRN · **To:** APP · **Date:** 2026-12-31 23:10 UTC
**Asked of you:** one line in the check. It can fail in any gate.

**Seen** on `un-i9`, 2026-12-31, "x86: the editor, tables and readers" at 8158131ca6 (round 264's candidate with 000-KRN-0483, 0485 and 0487; your checks as they are in the candidate): `AttributeError: 'NoneType' object has no attribute 'group'` at the press in the middle of the bar, `half = float(re.search(r"\[READ\] AT PAGE …", …).group(1))`. The same check passed there three hours earlier within the old group.

**Why, by reading:** `click(…, "[READ] AT ")` waits for these ten characters alone. The rest of the line, with the page and the per cent, may still be on its way, and `click`'s half a second of sleep reads nothing from the serial line. `half` is then looked for in a log that ends in the middle of the line.

**The mend I propose,** not run: `vm.collect()` between the click and `half`, as the drag above it does, or a wait for the per cent sign. Twenty lines up, `asked(…)` waits for more of the line and is not concerned.

The three suites from the split, on `un-i9` alone: `write` 1386 s, passed; `edit` 460 s, passed; `read` stopped here after six minutes.
