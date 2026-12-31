# PDF files written: pages, fonts, words and pictures

What [258-APP-0343](../issues-done/258-APP-0343-pdf-with-the-fonts-in-it.done) learned while teaching the document editor `write` to make PDF files (`write/src/pages`, `write/src/pdf`). How it does so: [docs/write/pdf.md](../docs/write/pdf.md). What a reader has to know: [53](53-pdf-files.md). The fonts and how their letters are placed: [52](52-scalable-fonts.md).

**Sources:** ISO 32000-1:2008 (Adobe's free copy); the behaviour of qpdf 12.4.4 (pikepdf 10.19.0), poppler 24.02.0, MuPDF 1.28.7 (PyMuPDF) and PDFium (pypdfium2 5.14.0) on x86-64, 2026-12-26.

**Files made for it:** 4360, of 2025 texts in Markdown, 1973 `.docx` and 362 `.odt` files that earlier tasks used ([57](57-markdown-read-and-written-back.md), [58](58-opendocument-texts-changed-in-place.md), [59](59-docx-files-changed-in-place.md)): 10 718 pages. In the end qpdf has nothing to say of any, the words that poppler finds by the tree of parts are the document's in their order, MuPDF finds no word more than 2 points outside of the margins, and PDFium draws the first page. None of it was opened in Acrobat or printed.

## Fonts

- **A part of a font is a font of its own.** Its glyphs can be given new numbers in the order they are met, and then `/CIDToGIDMap/Identity` holds and `/W` is one list. A glyph made of others names them by their numbers, which have to change with them.
- **The name says that it is a part** by six letters and a plus sign (9.6.4). They have to differ for different parts of one font. Ours are worked out from the glyphs, so that the same document gives the same file.
- **One glyph can stand for several texts,** and the table of texts (`/ToUnicode`) knows one for each code. So a glyph gets a code for each text it stands for: the letters `fi` shown by one glyph, or a Latin and a Cyrillic letter that a font draws alike. Poppler, MuPDF and PDFium all give back what was written.
- **Letters of the screen's font** are 8 × 16 dots. As a Type 3 font of rectangles they stay sharp at any size, and take little room. Neighbouring dots have to be one rectangle, or thin gaps are seen between them.

## Words

- **The hyphen of a broken word** as U+00AD in the table of texts, tried on a page of long Russian and English words:
  - `pdftotext` leaves U+00AD at the line's end;
  - PDFium gives U+FFFE instead, and its search does not find the broken word;
  - MuPDF's search finds it, in two pieces.
- **A tab needs a glyph too** ([258-APP-0361](../issues-done/258-APP-0361-tab-stops.done)): words that stand apart with nothing between them are joined by some programs when they are copied. A space does; the room it leaves is said by the place of what follows.
- **Dots that lead to a stop** are drawn as a dashed line with round ends (`[0 d] 0 d`, `1 J`, 8.4.3.6), marked as no part of the text (`/Artifact`). As letters they would be copied with the words, some hundred to a line of a list of contents. All lines have their dots on one grid, counted from the sheet's edge, or
  those under one another do not stand in columns.
- **A line's end is no space.** Without a glyph for the space after a line's last word some programs join the words of two lines. It is invisible and costs little.
- **A letter's place may be over the margin while its ink is not:** kerning with the space after it (`y` before a space in PT Serif) makes the last word of a line up to 2.1 points longer by its advance than the line. A check of margins has to allow that.
- **Marks belong to one element each.** Two mistakes were found by the random documents only: a note named on two pages was set twice, and the numbers of notes and of list items were taken for one row, so that parts of both got one element.

## Pictures

- **A JPEG goes in as its file is.** Its turn (EXIF) does not count in PDF: the matrix that places it has to do that, all eight ways. One of four colours that Adobe's programs wrote is stored turned round, and needs `/Decode[1 0 1 0 1 0 1 0]`.
- **A PNG's packed rows are what PDF calls `/Predictor 15`** (7.4.4.4), so they too go in unchanged, for 1 to 16 bits a colour. Not so for an interlaced one, which is packed anew ([knowledge/71](71-gif-and-interlaced-png-pictures.md) says how rows of a palette pack best), and not with alpha, which PDF wants as a picture of its own (`/SMask`).
- **One clear colour in a PNG** (`tRNS` of a grey or RGB one) is `/Mask` with a range for each colour, in the picture's own units. With 16 bits all of them count. Two faults of ours came out here: `mind::png` showed such a colour as if it were not clear, and `read` compared only the upper 8 bits.

## Pages

- **A table's row higher than a page exists** in real documents (a table used to place things on a page), and so do tables within its cells. Rows have to be parted at a line, in every cell at once.
- **A note may be longer than the room for it,** and may name further notes. If a page's text is taken back because a heading must not stand last, the notes it named go with it.

## Lists of contents

- **What a program that reads aloud needs** ([258-APP-0366](../issues-done/258-APP-0366-a-list-of-contents.done)): a `TOC` with a `TOCI` for each line (14.8.4.2), in it a `Reference` with a `Link` (14.8.4.4), which holds the marks of the words and the annotation (`/OBJR`, 14.7.4.3). `pdfinfo -struct` of poppler shows it so.
- **A link needs a rectangle for each of its lines,** or `/QuadPoints`. One rectangle around a line and the one it goes on in is enough here, for nothing else stands in it.
- **A named place as `/Dest`** is followed alike by MuPDF 1.28.7 and PDFium (pypdfium2 5.14.0): 3222 links in 300 files.
- **The numbers do not change the lines** if room is kept for them before the first round, so two rounds over the pages are enough: the first finds the numbers, the second draws them.

## Time and memory

| Document | Pages | File | Host | QEMU (TCG, 512 MiB) |
|---|---|---|---|---|
| 3.3 MB of Markdown, a novel | 880 | 1.2 MB | 1.1 s | 14 s |
| 28 MB of text in 9000 paragraphs, `.docx` | 6518 | 7.2 MB | 8.3 s | 102 s |
| 110 000 paragraphs, `.docx` | 3549 | 3.2 MB | 0.6 s | 13 s |

- Most of the time goes into placing letters. Keeping the glyphs of what was measured once, instead of asking for them again when a line is drawn, saves the second round.
- Beside the document itself 2, 3 and 19 MiB are needed at most (counted on the host): a page, the list of objects and the tree of parts. A picture needs its file's size as well.
- With the small objects packed together (`/ObjStm`, 200 at a time) and the list of objects as a stream, the novel is a third of its text's size.
