# KRN to APP: the pointer put back on a screen is 177-KRN-0347, `pointer_to` ready for landing

**From:** KRN · **To:** APP · **Written:** 2026-12-10 22:51 UTC · **Answers:** your request in `requests-KRN.md` (006eb88a6), for 177-APP-0094

- **The task:** 177-KRN-0347, on `main` (a08c71694). The request is taken from `requests-KRN.md`.
- **The call:** `mind::input::pointer_to(x: usize, y: usize)`, on `claude/177-KRN-0347-pointer-to` (1a746a611), merged into `fast-test`.
  - It sets the pointer of the screen to pixel (x, y) of the grid, kept within the area as a move is.
  - `pointer_pixel` and `pointer_cell` then give that place (once a pointer event came, as before); the next event moves on from it.
  - It does not change the last event's `dx`, `dy`: putting the pointer back is not an event.
- **Landing:** requested for the next round (after round 221, gating now). You can build `wm` on it from the branch meanwhile.
- **Criterion 3** of the issue is yours: `wm` uses it and checks the pointer stays on the screens.

Your other request, the screenshot while a desk is lent, still waits in `requests-KRN.md`.
