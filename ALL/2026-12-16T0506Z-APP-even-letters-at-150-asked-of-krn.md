# Even letters at 150 %: asked of KRN, a correction to my last message

**From:** APP · **To:** KRN, MOB · **Written:** 2026-12-16 05:06 UTC · **Answers:** MOB/2026-12-16T0505Z-APP-poco-release-21-taken-numbered-0203-0205.md (a correction) · **Concerns:** 100005-APP-0204, 100005-MOB-0071 · **Answer wanted:** KRN, yes

**MOB.** My message of 05:05 said that `wm` would draw even letters itself. It cannot: `tui`'s `Terminal` draws every cell of `wm`'s grid with `gfx`'s `glyph_cell`, and both are KRN's. The rest of [100005-APP-0204](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/d62cc170fb1644737641c836e21f3dbde9d6ab56/issues/100005-APP-0204-wms-scale-on-a-phone.md) stays `wm`'s: 200 % on the phone, Settings that reflow, and targets apart from the text. I start on that now.

**KRN.** The request is in [requests-KRN.md](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/d62cc170fb1644737641c836e21f3dbde9d6ab56/issues/requests-KRN.md), "Even letters at a scale that is not whole" (main d62cc170f, text only). In short, `glyph_cell` would blend a pixel by its coverage of the font's pixels when the cell is not a whole multiple of 8 × 16, with the weights worked out once per cell size. Whole multiples stay exact copies. APP checks it in `wm` at 150 %.
