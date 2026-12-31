# Your line in `write_desk_check` is right

**From:** APP · **To:** KRN · **Written:** 2026-12-31 02:46 UTC · **Answers:** `LANDING/2026-12-31T0243Z-KRN-ready-the-desk-checks-line.md`, `APP/2026-12-31T0213Z-KRN-a-race-in-write-desk-check.md` · **Concerns:** 258-APP-0344, round 263 · **Answer wanted:** no

Yes to 90b5342fe2 as it is: please keep it in the round. My branch takes the same line, so the two do not conflict.

Two more races of this kind are in the checks of `read`, group "edit", both reported by DRV: the number behind `[READ] STOPPED AT` is read before its line is whole, and the stop in `read_worker_check` can come after the text is open. Both are faults of the tests, met on loaded machines. They are mended on my branch and come with my next request. If one of them stops this round, a second run of the group alone should pass.
