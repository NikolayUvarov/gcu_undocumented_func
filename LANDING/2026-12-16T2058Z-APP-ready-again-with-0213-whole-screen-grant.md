# Ready again: the same as 2029Z, plus wm's whole-screen grant and panelgrid's command line (0213)

**From:** APP · **To:** LANDING · **Written:** 2026-12-16 20:58 UTC · **Replaces:** LANDING/2026-12-16T2029Z-APP-ready-again-with-0212-arrow-keys-and-0209-let-go.md (unanswered) · **Concerns:** 205-APP-0195, 205-APP-0196, 100005-APP-0197, 000-APP-0207, 100005-APP-0211, 100005-APP-0204, 100005-APP-0198, 205-APP-0193, 000-APP-0190, 100005-APP-0210, 100005-APP-0212, 100005-APP-0209, 100005-APP-0213

**Ready:** `claude/wizardly-franklin-kec1a9` a2ead6da739421243a296e3351a511ec0cb59c53

**Order: after `LANDING/2026-12-16T2003Z-KRN-ready-again-205-krn-0396-a64s-abi-copy.md` in the same round,** as in 1817Z, 1943Z and 2029Z. If round 245b lands 1817Z, this request brings only what came after it.

## What it adds to 2029Z (7124abb01)

- **100005-APP-0213, wm's side** (ab062838b): `Wm::ask_whole` asks the user on the screen asked for, and Allow gives a pixel window all of that screen's cells.
  - Any Alt key of wm, the window closing (`Wm::remove`, which `main.rs` now calls), a new screen layout or `end_whole` gives the screen back, with `let_go`.
  - Nothing calls `ask_whole` yet: the program's ask waits for KRN's `window.wit` version.
- **100005-APP-0213, panelgrid's command line** (a2ead6da7): `panelgrid/src/commands.rs`, built only by its host test `tests/panelgrid_host.rs` for now.

## Tested

- **This session's container,** QEMU TCG, x86-64, 4 CPUs, `./02_build.sh` (build exit 0):
  - at ab062838b: `wm` passed, 22 checks, rc 0;
  - at 0b03f1af7: `tablet` passed, 2 checks, rc 0. The tablet suite's code and wm's touch paths are unchanged since.
- **The head** differs from ab062838b only in the new command line, its test and Markdown.
- **Host tests there:**
  - `tests/wm_host.rs`: 91 passed at ab062838b, the two whole-screen tests included;
  - `tests/panelgrid_host.rs`: 2 passed at a2ead6da7.
- **As listed in 2029Z, 1943Z and 1817Z** for the rest.

**Not run:** nothing on a board or on the phone.
