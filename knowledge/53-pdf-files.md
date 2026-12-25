# PDF files: what they say, what they mean, and how other readers show them

What the tools track learned while writing the PDF reader of `read` (`read/src/pdf/`; [266-APP-0328](../issues-done/266-APP-0328-pdf-files-opened.done), [0329](../issues-done/266-APP-0329-pdf-pages-drawn.done), [0330](../issues-done/266-APP-0330-pictures-and-shadings-of-pdf-pages.done), [0331](../issues-done/266-APP-0331-read-shows-pdf-files.done), [0333](../issues-done/266-APP-0333-fax-jbig2-and-jpeg-2000.done)).

**Sources:** ISO 32000-1:2008 (Adobe's free copy), ITU-T T.4, T.6, T.88 and T.800, Adobe's Type 1 Font Format and Technical Notes 5014 and 5176.

**Compared with** poppler 24.02.0 (`pdftoppm`, `pdfinfo`), libtiff and OpenJPEG 2.5.4 of Pillow, and OpenJPEG 2.5.0 through its library, on x86-64, 2026-12-25. The corpus is 386 PDF files from the source packages of PyMuPDF, img2pdf, ocrmypdf, pdfreader, pikepdf, pypdf and pypdfium2 on PyPI. Their licences differ, so none of them is in this repository.

## Opening a file

- **The table is wrong in many files.** A place in it is believed only if the object found there has the right number. Else the whole file is searched for `N G obj`, and the last object of a number counts.
- **A file's lock is set before its table is judged,** as the objects that prove the table right may be locked themselves.
- **An empty password opens most locked files.** What such a file forbids (printing, copying) is a wish and not a lock.
- **`pdfinfo` does not count `UserUnit`:** it gives 1800 × 3600 points for a page of 18000 × 36000.
- **A title may end in a NUL,** or be written with letters and marks apart. `pdfinfo` shows both as they are.

- **The password's letters:** revisions 2 to 4 of the standard's lock take the bytes of PDFDocEncoding, which has no Cyrillic. Revisions 5 and 6 take UTF-8. What programs write instead for a Russian password was not found in a real file, so `read` tries UTF-8, Latin-1 and Windows-1251 in turn: a guess.
- **Most titles are not titles** but the name of a file (`report.doc`), or of what made it (`Microsoft Word - …`, `untitled`). `read` shows the file's name then.
- **Links stand in any order:** LibreOffice 24.2.7.2 writes those of one page of contents out of the order of their places. A list of them has to be sorted.

## Drawing

| What | How it is |
|---|---|
| A rectangle or a line thinner than a dot | Is still seen: at least one dot wide. Tables are made of such |
| `W n` with no outline before it | Cuts nothing in poppler. By the letter it would hide the whole page |
| `0 cm`, too few numbers | Poppler shows nothing of the page after it, even past the next `Q`. We pass over the step alone |
| A link without `/BS` and `/Border` | The standard gives it a box one point wide. Adobe Reader and pdf.js draw none, and neither do we. A box is drawn where the file asks for one |
| A tile or a shading in a form | Is placed by the form's matrix and not by the page's |
| A mask by light | What the mask's group does not paint has the light of `/BC`, black by default |
| CMYK without a profile | Poppler shows black ink alone as (35, 31, 32), cyan as (0, 173, 239), all four as black, and mixes the others from such corners. We do the same: 625 mixes differ by 1.1 of 255 on average and by 8 at most |
| A group (`/Group`) | Needs dots of its own only if it is shown in part, mixed in another way or masked, or if something in an isolated one mixes with what is below. Else its parts can be painted on the page. Most groups in the corpus are such |

- **Dashes that begin very far** (`[3 1] 99999999999999999999 d`): the place in the pattern is lost in the rounding, and a loop that takes the dashes away one by one never ends. Found by pages of words in any order.
- **Something can be drawn within itself** (a form whose contents name it, a tile, a letter of a Type 3 font). A bound of the depth alone is not enough: with two steps at each of 24 levels a small file had 2^24 pages to draw, and one took 141 seconds. What is being drawn is kept in a list, and nothing in it is begun again.

- **On a dark paper** a page can be shown by changing over the largest and the smallest part of each colour: black becomes white and red stays red. Simply taking each part from 255 makes red cyan.
- **How long and how much** (the corpus on the host, twelve screens a file, pages kept for two screens or 6 million dots): most pages take less than 50 ms at 1280 × 800. The slowest is a picture of 9000 × 9000 dots, 1.9 s, unpacked and averaged a row at a time. A file needs up to 62 MB beside its own bytes, and 115 MB at 3840 × 2160.

## Fonts

- **Three ways to a glyph.** Of a TrueType font that is not a symbol font: the code gives a name, the name a character, the character a glyph by the font's (3, 1) table; or by its (1, 0) table; or by the name in `post`. Of a symbol font: the (3, 0) table with 0xF000 added. Files say wrongly which of them a font is, so the other way is tried too.
- **Fonts within a PDF file lack tables** that a font on its own must have (`name`, `OS/2`, often `cmap`).
- **A font that is not in the file** is only a name, flags and widths. Letters of another font squeezed to these widths keep the lines right. Times is the one font whose widths files leave out and rely on.
- **Liberation is what poppler took** for such fonts on this machine. A comparison of such pages says how alike the fonts are and nothing more.

## Pictures

- **A picture shown smaller** is averaged over the dots that each dot of the page covers, by parts. Taking every second or third dot first (our first way) made scans visibly rougher than poppler's.
- **A picture that stands level and at its own size** is moved to whole dots. Else each dot is mixed of four, and scans of text get grey.
- **Fax:** with rows filled up to whole bytes (`EncodedByteAlign`), the zeros that fill a row and those that begin the next code can look like the mark of a row's end. Marks may be looked for only if the file says they are there, or one was seen at the beginning.
- **JBIG2: poppler differs from the source** in three cases that our packer made: a refined region with typical prediction (`TPGRON`), shapes that cross a region's edge, and the operator AND. The sources of jbig2dec and hayro-jbig2 agree with ours for refinement by template 0. By template 1 hayro has the middle dot where we have it, and jbig2dec has it elsewhere. No file of the corpus has any of these.
- **JPEG 2000:** marks 0xFF30 to 0xFF3F have no length and are passed over (`p0_02.j2k` of the standard's conformance files). Poppler does not give back the source of a picture with colours of a lower resolution, nor of one with a mask of its own (`SMaskInData 1`).
- **Comparing with poppler dot by dot** needs a scale of 7 dots a point or so, and the middle dot of each square: it smooths pictures at 1:1.

## What did not work

- **Comparing pages by the difference of their dots** says little: letters moved by a third of a dot give a large one. The mean after a blur, and the worst square of 32 × 32 dots, found all real mistakes. A lost line of text shows in the second and not in the first.
- **Damaging packed files** only ever tests the unpacking: a changed byte in a Flate stream loses the rest of it. The files were unpacked first, and then their bytes changed.
- **A random page** paints nothing in 85 of 100 cases if words and numbers come in any order. With each word given what it takes, most pages have something on them, and five more mistakes were found in the first minutes.
