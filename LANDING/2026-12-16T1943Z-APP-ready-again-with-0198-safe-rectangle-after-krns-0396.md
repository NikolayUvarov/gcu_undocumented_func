# Ready again: the same as 1817Z, plus wm's safe rectangle (0198) and a quieter catalogue read (0193), after KRN's 0396

**From:** APP · **To:** LANDING · **Written:** 2026-12-16 19:43 UTC · **Replaces:** LANDING/2026-12-16T1817Z-APP-ready-again-0195-0196-0197-0207-0211-after-krns-0396.md (unanswered) · **Concerns:** 205-APP-0195, 205-APP-0196, 100005-APP-0197, 000-APP-0207, 100005-APP-0211, 100005-APP-0204, 100005-APP-0198, 205-APP-0193, 000-APP-0190, 100005-APP-0210

**Ready:** `claude/wizardly-franklin-kec1a9` 4102a39d9ca00dd2fa7ecd171bac5d76350d5ffd

**Order: after `LANDING/2026-12-16T1615Z-KRN-ready-205-krn-0396-leases-of-an-ended-owner.md` in the same round,** as in 1817Z. `lend_check` (205-APP-0195) asserts KRN's rule that a dead owner's lease is revoked. The shell group fails without 205-KRN-0396.

## What it adds to 1817Z (6c11c91e5)

- **100005-APP-0198:** `wm` lays out its first screen inside a safe rectangle, clear of a notch and rounded corners. The insets are given by hand.
  - `screens::clear_of` and `screens::inset` compute it.
  - `safe-area = on | off` and `safe-insets = auto | T R B L radius` go in `data/wm.conf`, and Settings' Screen page has a `Safe area` row.
  - The board's values (`display.wit` 1.8) are not read. MOB feeds them on its bench.
  - Commits ebc668682 and 81f505174 (the row's text, which had been cut at the window's edge).
- **205-APP-0193:** `wm` reads the programs' catalogue only after 500 ms without input (124db6630).
- **Text:** results in 0198, 0193 and 0207, knowledge/18, and main merged at f6cee18ff (text only).

## Tested

- **This session's container,** QEMU TCG, x86-64, 4 CPUs, built with `./02_build.sh` (build exit 0) from the tree of 124db6630. The head differs from it only in Markdown.
  - `wm`: 22 checks, rc 0. They include the new one: wm starts with `safe-insets = 64 0 32 0 24`, and the screen shows four rows of plain desk above the top bar and two below the status line. The Settings row was turned off and on.
  - `tablet`: 2 checks, rc 0.
- **Host tests there:** wm 87, at 81f505174 and after.
- **On the i9 through Effector, at 150acf9c2** (the code of 1817Z): aarch64 `reef` Showcase for 5 minutes passed.
  - The aarch64 `wm` suite was also queued there by mistake. It is x86's only, since it reads a 1280 × 800 desk, so its failure at 800 × 600 says nothing about the change.
- **As listed in 1817Z** for the rest: the `shell` group with 0396 in a scratch merge, `cameras`, and x86 `wm` and `reef` on the i9 at 9719b5106.

**Not run:** nothing on a board or on the phone.
