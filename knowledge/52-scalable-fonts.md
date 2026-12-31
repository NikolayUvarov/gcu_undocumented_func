# Scalable fonts: OpenType outlines, smooth edges and shaping, compared with FreeType and HarfBuzz

What [256-APP-0324](../issues-done/256-APP-0324-scalable-fonts-in-libmind.done) learned while writing `mind::opentype`, `cff`, `raster` and `shape`. Measured on 2026-12-25 in a container on x86-64, one core, `rustc -O`, against the libraries of its system: FreeType 2.13.2 and HarfBuzz 8.3.0. The fonts of ours, their source and licence: [third_party/fonts/SOURCE.md](../third_party/fonts/SOURCE.md).

The code is the project's own, from [Microsoft's OpenType specification](https://learn.microsoft.com/en-us/typography/opentype/spec/) and Adobe's technical notes 5176 (CFF) and 5177 (Type 2 programs). FreeType and HarfBuzz were only run, for comparison.

## Outlines and edges

- **All glyphs of 117 font files,** 813 434 of them in their faces (DejaVu, Liberation, FreeFont, Caladea, Carlito, JetBrains Mono, Inter, Loma and others of TLWG, Unifont, IPA, WenQuanYi, OpenSymbol, PT; `glyf` and `CFF `), at 12, 16⅓, 40 and 200 pixels an em, FreeType without hinting: no character mapped otherwise, no width that differs.
- **The edges:** the mean difference is 0.04 to 0.30 of 255, the worst pixel of a file 22 to 55, but for one face (below).
  - Where they differ most, ours is nearer to the exact picture, for which FreeType drew the glyph eight times larger and each 64 pixels were put together: for one glyph of Inter our worst pixel is off by 10, FreeType's by 54. FreeType rounds each point to 1/64 of a pixel; ours are kept to 1/256.
  - A font may ask for whole pixels (`head.flags`, bit 3): FreeType then rounds the size. That is the difference in WenQuanYi Zen Hei Sharp, of up to 153, at 16⅓; ours does not round.
- **Where a glyph stands:** its outline is moved so that its left side lies where `hmtx` says, whatever `head.flags` says of it. A glyph made of parts takes the measures of the part that has the flag `USE_MY_METRICS` for this too. Without that, 200 pixels an em showed strokes 0.2 of a pixel aside in WenQuanYi Zen Hei; only the comparison of every glyph found it.
- **The method:** the exact area of each pixel under each edge, in whole numbers, summed along the row; programs here are built without floating point. A curve is cut into lines by how far it bends.
- **Time:** 1.0 to 1.4 of FreeType's, 1.24 in the middle; the 719 glyphs of PT Serif at four sizes take 33 ms.
- **An em is not a letter's height.** At one size PT Serif's small letters are half an em high, so their tops fall between pixels at most sizes. `Scale::fitted` makes that height whole pixels, the one thing of hinting that a page of text gains most from; widths stay as they are.

## Characters to glyphs in their places

- **10 497 runs of real text**, Russian and English (this repository's `docs/tools` and the Constitution), in 27 fonts: the same glyphs in the same places as HarfBuzz's, all of them.
- **Made-up words** of letters, digits and marks, 4000 for each script a font has: the same in PT, DejaVu, Liberation, Inter, JetBrains Mono, FreeSans, FreeSerif, Caladea, Loma, IPA Gothic but for what follows.
  - several marks on one letter in an order other than Unicode's canonical one: HarfBuzz sorts them first, ours does not;
  - words that begin with a Coptic letter and go on in Greek ones: the comparison lets HarfBuzz tell the script by the first letter, ours takes the block of both for Greek;
  - marks in a font that has no places for them, on purpose (below).
- **Three things the specification does not say plainly:**
  - In pair adjustment by classes (GPOS 2, format 2) a second glyph of class 0 is not a pair: the next subtable is asked. With it taken as a pair of zero, later subtables never came to their turn.
  - A mark goes onto the mark before it (GPOS 6) only when no letter stands between them, though the rule's flags say that it passes over letters. Ours looked past the letter at first, and 431 of 20 000 made-up words in FreeSerif had an accent on the letter before; real text did not show it.
  - Characters that are not seen (a soft hyphen, a joiner) are passed over when a rule matches, but a zero-width non-joiner keeps two letters from a ligature.
- **PT Serif has kerning and ligatures, but no places for marks** (GPOS without `mark`). Russian books put a stress mark (U+0301) after a vowel, and HarfBuzz leaves it where the pen is, beside the letter. Ours puts a mark over the middle of its letter when the font says nothing; За́мок and вокза́л look right.
- **Time:** 1.1 to 12 times HarfBuzz's, by the font: the longest for JetBrains Mono, 1.7 times for PT Serif, whose 685 677 glyphs in 18 497 runs take 0.12 s.

## Lines that reach both edges

`read` sets its pages with PT Serif (266-APP-0325, `libmind/src/breaking.rs`, which `write` uses too). The ends of a paragraph's lines are chosen together (D. E. Knuth, M. F. Plass, "Breaking Paragraphs into Lines", 1981), in whole numbers. Measured on 2026-12-25 on the host, letters of 20 pixels, columns of 440 to 560:

| Text | Lines | End in a broken word | Two such in a row | Spaces off their width by |
|---|---|---|---|---|
| The Constitution in Russian, 80 paragraphs | 3015 | 60.9 % | 32.0 % | 45 % |
| "Pride and Prejudice", 100 paragraphs | 3711 | 17.2 % | 2.4 % | 29 % |
| A made-up Russian tale | 50 | 26.0 % | 6.0 % | 41 % |

- **The costs hardly matter for Russian,** the length of its words does. With the cost of a broken word at 50 or 200, of two in a row at 10 000 or 40 000 (squared badness), and lines without a broken word let twice as bad or four times, the Constitution's share stayed between 60.4 and 61.6 %. English went from 19.4 to 15.6 %.
  - PT Serif's space is 0.243 of an em, 5 pixels here, and may grow by a half. So a line of ten words fits within some 40 pixels, while a word of the Constitution takes 81 in the middle and one of the English novel 44.
- **A bound on how bad a line counts is a mistake.** With the badness cut off at 10 000, a line of one space grown by 58 of its widths cost no more than one grown by 2.3 of its width, and such lines came where a neighbour could have taken a word. Without the bound the worst is three widths, and a line that would need more is left unspread.
- **Words with a hyphen of their own** (`научно-техническая`) are broken elsewhere only when nothing else gives a line.
- **Letters beside a space may stand nearer than the space is wide:** PT Serif kerns pairs with it. A line's width is that of its glyphs as set, never the sum of the letters' own.
- **No width does not mean a mark** (258-APP-0344). A word too long for its line is broken anywhere, but not before a combining mark (`й` written as `и` and U+0306). Looking for letters without a width of their own finds the marks, and also the second letter of a ligature: PT Serif's `fi` is one glyph, all of its width is the `f`'s, and lines were then kept too long. Marks are told by their characters (`mind::shape::mark`).
- **One set of lines for every size** (258-APP-0344). `write` sets a page once, in 1/1024 of a point, and draws it at 25 to 400 %: each glyph at its place rounded to a quarter of a pixel. The lines end where they do on paper, at any size. Setting the text anew for each size in whole pixels would not keep them there.

## The fonts of an EPUB book

`read` sets a book in the fonts it brings (266-APP-0326, `read/src/embedded.rs`, `mind::opentype::unpacked`). Of the books at hand one has any: Wikisource's export of Gogol's "The Nose" (fetched on 2026-12-24), with four files of FreeSerif, 7.8 MB in all, for one family.

- **Two ways to hide a font,** neither of them protection. Both change its first bytes by exclusive or with a key made of the book's name, and `META-INF/encryption.xml` says which files are so:

  | Algorithm | Bytes changed | Key |
  |---|---|---|
  | `http://www.idpf.org/2008/embedding` ([EPUB 3.3, "Font obfuscation"](https://www.w3.org/TR/epub-33/#sec-font-obfuscation)) | 1040 | SHA-1 of the unique identifier without its white space, 20 bytes |
  | `http://ns.adobe.com/pdf/enc#RC` (Adobe's, from before it) | 1024 | the identifier's UUID, 16 bytes |

  - The right key is known by the font's first four bytes, so `read` tries a book's other identifiers when the unique one does not do, and takes a file that is said to be hidden and is not. No book with hidden fonts was at hand: tried on books made here, by two codes, in Rust and in Python.
- **WOFF 1.0** ([W3C](https://www.w3.org/TR/WOFF/)) is the same tables, each packed by zlib if that makes it smaller. Sixteen files of PT Serif from npm's `@fontsource/pt-serif` 5.3.1 were unpacked and opened with their right names, weights and slants. WOFF2 packs with Brotli and writes `glyf` anew: not read.
- **Names in a sheet** are compared without their case. `font-weight: 800` is what FreeSerif's bold calls itself there, so the nearest weight is looked for, not an equal one.
- **Reading only what a page needs** matters: the first page of that book takes 105 ms on the host with two fonts of 5.8 MB to unpack from the archive, a page after it 3 ms, as with the reader's own fonts.

## Broken fonts

A book may bring its own fonts, so they are strangers' files. 200 000 fonts, made of ten good ones by changing one to twelve bytes in each and cutting some short: 150 813 opened, 5.57 million glyphs drawn and four lines set with each, with overflow checks. Nothing panicked.

- **Work is bounded, not only reads:** a glyph has 65 536 points, 256 parts and 6 levels at most; a line of text 1024 rules tried for each character.
- **What to count matters:** with only the lookups counted, four lines in one of the broken fonts took 2.55 s. With every rule tried counted, the slowest is 3 ms, and 40 glyphs 4 ms. Honest fonts take up to 329 a character (JetBrains Mono, for its signs of programs).
- **A budget for the whole line,** the first choice, ran out on honest lines of several thousand characters.

## Not done

- **Hinting:** the instructions in `glyf` fonts and the hints of CFF are not run.
- **Variable fonts** show only their default look; CFF2 and WOFF2 are refused by name; colour glyphs and bitmaps are not read (NotoColorEmoji has nothing else).
- **Text from right to left,** Arabic joining, Indic reordering, vertical text.
- **Type 1 fonts and CFF outside an OpenType file,** which PDF needs.
