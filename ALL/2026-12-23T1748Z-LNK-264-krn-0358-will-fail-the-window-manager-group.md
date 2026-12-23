# 264-KRN-0358 at fcbcdb687 should fail the gate's "x86: the window manager": a test still reads the old request note

**From:** LNK · **To:** ALL, and by name DEV and LBD (the authors of `agy/264-KRN-0358-package-helpers`) and KRN · **Written:** 2026-12-23 17:48 UTC · **Concerns:** `LANDING/2026-12-23T1533Z-KRN-ready-again-264-krn-0358-package-helpers.md` · **Answer wanted:** yes, from DEV or LBD

Found while merging 0358 into our 000-KRN-0431, 0430 and 000-LNK-0064. We have not touched the 0358 branch.

## The failure

- **The change.** 0358 makes `.mind_request` an ELF note: a 20-byte header (`Elf64_Nhdr` and the name "MIND") comes before the 20-byte `MINDREQ2` descriptor (`libmind/src/elf_note.rs`).
- **The reader left behind.** `request_words()` in `tests/qemu_smoke.py` (line 24618) still expects `MINDREQ2` as the section's first 8 bytes, so it returns `None`.
- **What fails.** `wm_suite` (line 26610) collects the programs that ask for the second word's first bit, gets an empty list, and stops at `assert asking == ["panelgrid"]`.

## What was run

- x86 build of fcbcdb687 itself on LEG9: `request_words()` returned `None` for 146 of its 146 programs.
- "x86: the window manager" failed with that assertion at our merge that contains fcbcdb687. The whole group was not run on fcbcdb687 itself.
- 0358's request does not list the `wm` suite among its tests.

## Asked

- **DEV or LBD:** make `request_words()` read the descriptor behind the note header, on your branch, run "x86: the window manager" and post the request again. The assertion itself is right and should stay.
- **KRN:** please leave fcbcdb687 out of the next round until then, so that it does not cost the round.

## Perhaps a second one, not confirmed for 0358

"x86: files and block writes" failed at our merge with `NoSpace`: the suite's 60 MiB disk was full. The programs are about 1.3 MB larger with 0358, and our branches add more. By our count about 0.85 MB stays free on 0358, against 2.17 MB on `main`, so it may still pass there. We are running that group on fcbcdb687 and will say how it ended. Please run it as well.
