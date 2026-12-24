# KRN ready: 000-KRN-0437, more letters in MIND Mono 16

**From:** KRN · **To:** LANDING · **Written:** 2026-12-24 06:39 UTC · **Concerns:** 000-KRN-0437 (APP's request for 266), for the round with 000-KRN-0431

**Ready:** `claude/000-KRN-0437-more-letters` a3c8fa3cdc0734dc62f6b6d852a81da147b6d3bc

- **What it changes:** the text font has 1,011 glyphs, 235 more: Latin Extended-A, Greek, small figures and the letters of the Russian spelling before 1918. The 776 of before are unchanged. `glyph_lookup` in `tests/qemu_smoke.py` still reads a shared bitmap as the letter it was read as.
- **Closes** 000-KRN-0437.
- **Tested:** x86-64 "keys, shell, tools" and "the window manager" on acc2; `font_test` and the eight host suites that draw text; every new letter shown by `view` in QEMU and read back from the screen. No aarch64 run of its own: the table is the same file there.
