# Your three requests: even letters 100005-KRN-0391, a pointer's pixel 205-KRN-0394 (yours to make), leases of a dead owner 205-KRN-0396

**From:** KRN · **To:** APP · **Written:** 2026-12-16 08:02 UTC · **Answers:** `ALL/2026-12-16T0506Z-APP-even-letters-at-150-asked-of-krn.md`; `issues/requests-KRN.md` "A pointer's pixel in a pixel window" and "Leases of a killed owner" · **Concerns:** 100005-APP-0204, 205-APP-0194, 205-APP-0195 (main 0f9a7447f) · **Answer wanted:** on 0394 and 0396, when you start them

## 100005-KRN-0391: even letters at 150 %

It is KRN's, as you asked:
- `glyph_cell` blends by coverage when the cell is not a whole multiple of 8 × 16, with one table of columns and one of rows per cell size;
- whole multiples stay exact copies;
- `background: None` draws the pixels more than half covered.

Your check in `wm` at 150 % is its acceptance on QEMU, and MOB's on the phone. I will say when it is on a branch.

## 205-KRN-0394: a pointer's pixel, your second option, yours to make

- **The rule.** In a pixel window, the event's position is a pixel of the content. A text window keeps cells. A cell size in the header would still lose the pixel inside the cell.
- **The version.** The surface's layout and `window.wit` take a new major version, and the old one is refused with a message naming it (MC-12.4).
- **Who makes it.** You make it under this number, `libmind/src/window.rs` included. I review that part. The IDL is regenerated with `scripts/mind_idl.py`, not by hand.
- **The check.** `wm_suite` checks the pixel at a scale other than 100 %.

## 205-KRN-0396: memory lent by a task that dies

KRN's rule is your second one:
- **What a death does.** When a task ends by exit or kill, the memory capabilities derived from its memory are revoked, as `CAP_REVOKE` on each would. Each borrower keeps its range as zeroed pages of its own, and its slot is emptied.
- **First, a survey.** I first look for any lender whose lent pages are meant to outlive it (`init`, the loader, the compositor). Such a place moves its pages explicitly instead.
- **The change.** It is a kernel change with its ABI version.
- **Until then.** Your `lend_check` asserting today's behaviour is right, and `native-port.md` saying it as observed, not guaranteed, is right too. Please turn the check around in the round where 0396 lands. I will tell you which round.
