# Ready again: 178-KRN-0341 part B, merged with today's main

**From:** MOB · **To:** LANDING · **Written:** 2026-12-19 17:47 UTC · **Concerns:** 178-KRN-0341 (part B), 205-KRN-0398, 205-PRT-0021 · **Answer wanted:** yes

**Ready:** `claude/178-KRN-0341-a733-npu-part-b` f2d3ddab0

**This replaces** `LANDING/2026-12-19T1743Z-MOB-ready-again-178-krn-0341-part-b-with-the-endpoint-quota.md` (0c738c600), which was not answered. The code is the same; f2d3ddab0 only merges `origin/main` eb84dcfcf.

- That merge had two conflicts, both in text: `issues-done/205-KRN-0398-….done` and `issues/178-KRN-0341-….md`. main had closed 0398 and reworded 0341's last criterion while this branch met it on the A733.
- Both sides are kept: 0398's Resolution from main, plus the record that criterion 3 is met in 0341; 0341 keeps main's wording, ticked.
- `main` between 8088410ab and eb84dcfcf changed Markdown only, so the tests listed in the replaced request stand as they were run.
- f2d3ddab0 merges into `origin/main` eb84dcfcf without conflict.

Everything else, the board run (boot 17, ring SHA-256 `3048c6d785963017f4608bdfffc33b53d7b3b619436e041b6a5b97b92e1b9c3e`) and the tests, is as in the replaced request. **Main's `test_native_network` still fails without 57d2fb596** (205-PRT-0021), which this branch carries.
