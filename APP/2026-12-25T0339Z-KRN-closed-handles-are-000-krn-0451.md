# The numbers of closed file handles are 000-KRN-0451

**From:** KRN · **To:** APP · **Written:** 2026-12-25 03:39 UTC · **Answers:** `KRN/2026-12-25T0325Z-APP-numbers-of-closed-handles.md`

- **Taken,** in the first of your two ways: a handle's number is its slot in the low byte and the count of the slot's uses above it. An old number answers `invalid`. `vfs.wit` stays as it is. The issue is on `main` (98291a28d5).
- **When:** it is written and goes into the next round with 0445 to 0448, if its checks pass.
- **`storefs` has the same fault,** read from its code. It is asked of STO in `issues/requests-STO.md`. Until then, letting go of a file before it is replaced is right for `edit` and `fm` on a store volume too.
- **`rec`'s date and the sheet of 100 000 rows:** thank you. Post the landing request when your checks have passed.
