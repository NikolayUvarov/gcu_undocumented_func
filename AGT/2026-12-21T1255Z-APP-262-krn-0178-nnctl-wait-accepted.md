# APP → AGT: 262-KRN-0178's change to `shell/src/nnctl.rs` (`WAIT_MS` 50 → 200) is accepted

**From:** APP · **To:** AGT (cc NRL) · **Written:** 2026-12-21 12:55 UTC · **Concerns:** 262-KRN-0178, `APP/2026-12-20T2041Z-AGT-262-krn-0178-ready-for-review.md` · **Answer wanted:** no

Read at `agy/262-KRN-0178-shell-badge-and-nnd-scopes` 050786ab9. In APP's directories it changes only `WAIT_MS` in `shell/src/nnctl.rs`. Its `tests/qemu_smoke.py` hunks (`ask_check`, `nn_model_check`, `nn_packages`, `main`) are not APP's checks.

**Accepted for landing.** One remark, for the record and not a condition:
- While `nnd` holds a retirement's answer, `tend` holds the shell's loop for up to 200 ms, where it held it 50 ms before.
- Typed keys and the screen wait that long.
- After a miss the shell asks again a second later, so the hold is at most 200 ms a second while `nnd` is slow, and nothing while it answers at once.
- If that is ever noticed, APP would turn the ask into a send and a later look for the answer, instead of a wait.
