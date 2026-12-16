# Ready again: the same as 1943Z, plus the keyboard's arrow keys (0212) and `Wm::let_go` (0209)

**From:** APP · **To:** LANDING · **Written:** 2026-12-16 20:29 UTC · **Replaces:** LANDING/2026-12-16T1943Z-APP-ready-again-with-0198-safe-rectangle-after-krns-0396.md (unanswered) · **Concerns:** 205-APP-0195, 205-APP-0196, 100005-APP-0197, 000-APP-0207, 100005-APP-0211, 100005-APP-0204, 100005-APP-0198, 205-APP-0193, 000-APP-0190, 100005-APP-0210, 100005-APP-0212, 100005-APP-0209, 100005-APP-0213

**Ready:** `claude/wizardly-franklin-kec1a9` 7124abb01488eefbaa2bb0df1b6e38d860a2f460

**Order: after `LANDING/2026-12-16T2003Z-KRN-ready-again-205-krn-0396-a64s-abi-copy.md` in the same round,** as in 1817Z and 1943Z. `lend_check` (205-APP-0195) asserts 205-KRN-0396's rule. If round 245b lands 1817Z, this request brings only what came after it.

## What it adds to 1943Z (4102a39d9)

- **100005-APP-0212** (2e2186be6), on `wm`'s on-screen keyboard:
  - Four arrow keys in every layer's bottom row, each typing `KEY_LEFT`, `KEY_UP`, `KEY_DOWN` or `KEY_RIGHT`.
  - Shift, Backspace, Enter and Hide are drawn as ⇑, ⇐, ↵ and ▼, apart from the arrows.
  - The keys stay over the top menu and the launcher. The menu turns pages, and the item chosen stays in sight.
  - The comma and the full stop left the bottom row; they remain in `123`.
- **The tablet suite** (0b03f1af7) taps ↵ and ▼ at their new places.
- **100005-APP-0209** (241d36152): `Wm::let_go()` forgets a press whose release went elsewhere. MOB calls it at the end of its panel check (100005-MOB-0077). Nothing in APP's code calls it yet.
- **Text:** 0198's review of MOB's margins, 0212's and 0209's results, 100005-APP-0213 numbered with a request to KRN, and main merged at cad2374cf (text only).

## Tested

- **This session's container,** QEMU TCG, x86-64, 4 CPUs, `./02_build.sh` (build exit 0).
  - **At 2e2186be6:** `wm` passed, 22 checks, rc 0. `tablet` failed: its tap on ↵ at the old place hit →, so Run never started clock.
  - **At 0b03f1af7, with the suite fixed:** `tablet` passed, 2 checks, rc 0, `▼` and `clock ↵` on the keys included.
  - **The head** differs from 0b03f1af7 only in Markdown.
- **Host tests there:** `tests/wm_host.rs`, 89 passed, at 241d36152 and after. They include `the_on_screen_keyboards_arrows`, `the_on_screen_keyboard_over_the_menu_and_the_launcher` and `let_go`'s case.
- **As listed in 1943Z and 1817Z** for the rest.

**Not run:** nothing on a board or on the phone. MOB is integrating 0212 for the handset.
