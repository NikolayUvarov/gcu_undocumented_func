# 000-KRN-0437 — More letters in MIND Mono 16

**Type:** fonts, tests · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-24) · **Blocked by:** — · **Roadmap:** G / 000 · **Constitution:** MC-12.3

**Asked by:** APP, for [266](266-a-reader-for-texts-and-books.md) (`issues/requests-KRN.md`, 2026-12-24)

## Problem

`common/font16.rs` has 776 glyphs. A box stands for every letter outside them:

- In a book of 1922 from Project Gutenberg (30774) every `ѣ` is a box.
- Names in Polish, Czech or Turkish lose letters.
- Greek words lose all of theirs.
- Of the small figures only `¹ ² ³` are there.

The font's own source has most of these glyphs. `ter-u16n.bdf` of Terminus 4.49.1 (the archive that `fonts/README.md` names, its SHA-256 checked again on 2026-12-24) lacks only `Ѳ ѳ Ѵ ѵ`.

## Decision

All four rows of the request are taken, and the four missing letters of the old spelling as well:

| Glyphs | Count | From |
|---|---|---|
| Latin Extended-A, U+0100 to U+017F | 128 | the source |
| Greek, U+0384 to U+03CE | 72 | the source |
| superscripts and subscripts, U+2070 to U+208E | 29 | the source |
| `Ѣ ѣ`, U+0462 and U+0463 | 2 | the source |
| `Ѳ ѳ`, U+0472 and U+0473 | 2 | the source's `Ө ө` (U+04E8 and U+04E9), drawn the same |
| `Ѵ ѵ`, U+0474 and U+0475 | 2 | drawn for MIND Mono, as `⚡` was |

- **The cost** is 18 bytes a glyph: 235 glyphs add 4,230 bytes to each program that draws text and to the kernel, whose panic screen uses the same table.
- **Why all of them:** the table is one for every program, and a second table for a few of them would cost a build switch and a second test.

## Plan

1. `scripts/font_gen.py`: the ranges, the two letters taken from another code point, the two drawn ones; both font files made again from the source.
2. The bitmaps of the 776 glyphs there are now do not change.
3. `tests/qemu_smoke.py` reads the screen by matching bitmaps, and a glyph several letters share is read as the lowest code point. Greek `Γ`, `Π` and `π` are drawn like Cyrillic `Г`, `П` and `п` and stand before them, so the new letters must come last in that choice: what a test reads today stays as it is.
4. `tests/font_test.py` covers the new letters.
5. `fonts/README.md`, `THIRD_PARTY.md` and `docs/api` say what is in the font.

## Acceptance criteria

- [x] `font_gen.py --check` passes, and each of the 235 letters has a glyph of its own in `common/font16.rs`.
- [x] The 776 glyphs of before are unchanged.
- [x] The QEMU suites that read the screen pass without a change to what they expect.
- [x] A text with the new letters, shown in QEMU, has no box in it.

## Progress, 2026-12-24

Made on `claude/000-KRN-0437-more-letters`:

- **1,011 glyphs:** the 776 of before with their bitmaps unchanged (compared one by one), 231 more from the source, `Ѳ ѳ` from its `Ө ө`, `Ѵ ѵ` drawn.
- **What the tests read stays the same.** All 733 bitmaps of before are read as the same characters. With the old order `Г`, `П`, `п`, `к` and `ћ` would have become `Γ`, `Π`, `π`, `ĸ` and `ħ`.
- **On the screen** (x86-64, QEMU 8.2.2, 4 CPUs, this session's container, caf956ff3): `view` showed all 235 letters and four lines of Russian, Polish, Czech, Turkish, French and Greek words with small figures. Each was read back from the pixels, and no box was among them.
- **Passed on acc2** (x86-64): "keys, shell, tools" at caf956ff3 and "the window manager" at 6d24acfe1. Here: `font_test` and the eight host suites that draw or check text (`wm_host`, `window_host`, `glyph_scale_host`, `msg_host`, `www_host`, `mail_host`, `mastodon_host`, `telegram_host`; 152 tests).
- **Not taken:** polytonic Greek (U+1F00 to U+1FFF), which the source has only in part.

## Related

[266](266-a-reader-for-texts-and-books.md) (the reader that shows the books), [fonts/README.md](../fonts/README.md) (the font's source and licence).
