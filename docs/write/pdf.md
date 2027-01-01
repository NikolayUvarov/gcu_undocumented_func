# PDF files of `write`

Design page of how the document editor ([258](../../issues-done/258-wysiwyg-document-editor.done)) makes a PDF file, written with
[258-APP-0343](../../issues-done/258-APP-0343-pdf-with-the-fonts-in-it.done). It says how a document becomes pages, what is in the
file and what is not. What is said here is what `write/src/pages` and `write/src/pdf` do and `tests/write_pdf_host.rs` checks on the
host. How the program is used is in [docs/tools](../tools/README.md), section 4.23.

The format is PDF 1.7 ([ISO 32000-1:2008](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/PDF32000_2008.pdf)). `write`
makes such files and does not open them: `read` does. A PDF file is always a copy, and the document stays with its own file.

## 1. Pages

`write/src/pages` knows nothing of PDF: it puts a document on sheets, in parts of a point. The screen shows the same pages
([pages.md](pages.md)).

- **The sheet** is the document's own (258-APP-0354), with its margins. If the document says none, it is A4 with 25 mm at the left and 20 mm at
  the other sides, as a new `.docx` file has. Parts of a document may have sheets of their own (000-APP-0384).
- **The fonts** are PT Serif at 11 points for the text and PT Mono at 9.5 for programs, unless the document says otherwise of a kind of its
  paragraphs (258-APP-0355, [format.md](format.md), section 2). Letters they do not have come from Arimo, and the rest from the screen's font.
  Letters without serifs are Arimo's; it has no slanted ones here, so they are leant.
- **A line's height** is told as in Word and LibreOffice: 100 % is about 1.15 of the letters' size, whatever the font. A new document has
  120 %: 1.375 of the size for PT Serif and PT Mono, 1.38 for Arimo. A height of its own (`14pt`) has four fifths above where the letters stand.
- **Room between two paragraphs** is the larger of what the one has below and the other above, as ECMA-376 has it (17.3.1.33).
  LibreOffice does so for most `.docx` files, and in `.odt` files adds them unless the file says otherwise ([knowledge/58](../../knowledge/58-opendocument-texts-changed-in-place.md)). Those that `write`
  makes say it.
- **What is set in** (`left`, `right`, `first`): in the text and in quotes. An item, a note or a cell has a place of its own. The first line
  of what stands in the middle or at the right, of code, and of a picture is not set in more.
- **Lines** go on until a word has no room (`mind::breaking`). In a paragraph whose both sides are even, they are chosen for the
  paragraph as a whole, and Russian and English words are broken with hyphens, as in `read`.
- **Tabs** lead to the stops of their paragraph (258-APP-0361, [pages.md](pages.md), section 1).
- **Tables** have the widths and the place they say themselves (258-APP-0359, [pages.md](pages.md)), or columns as wide as their words need, within the page. A row that a page has no room for goes to the next one. One
  that is higher than a third of a page is parted. The table's head stands on each of its pages.
- **Columns** of a `.docx` file's sections are in the PDF as they are on the pages (000-APP-0418, [docx.md](docx.md), section 2).
- **Notes** stand at the foot of the page that names them first, in columns of text at that of their column, under a short line. A long one goes on over leaf.
- **What stands together:** a heading with what follows it, and the first two and the last two lines of a paragraph.
- **Heads and feet** (258-APP-0362, [pages.md](pages.md), section 1) stand as far from the paper's edges as the document says, and one that is higher than its margin takes room from the text. If one of
  them or the text says how many pages there are, all pages are made once before to count them. Those of a `.docx` file are the ones of its sections, with their numbers (000-APP-0419).
- **A list of contents** (258-APP-0366, [pages.md](pages.md), section 1) has the numbers of the pages in this file. All pages are made once before for them too.
- **A page's number** is at its foot, if there are two pages or more and the document is not a `.docx` or `.odt` file, which has only the numbers that are in it (258-APP-0363, 0364), in the middle of the margin there, unless the page has a foot of the document's own or one of the heads and
  feet says the number. A margin below of less than 18
  points (6.4 mm) has no room for it, and there is none.
- **What no page has room for** does not run off it: a table's head is left out on a page where the row after it would find no room, and
  a row in a note may take the whole page. If a line is higher than the page, each page has one, in a row of a table as well.

## 2. What is in the file

| Part | How |
|---|---|
| fonts | of each font only the glyphs that are used (TrueType within a Type 0 font). Each has the text it stands for, so that words can be found and copied |
| letters only the screen's font has | a font of drawn shapes (Type 3), with their texts too |
| words | lines of glyphs with their places. The hyphen that breaks a word at a line's end is a soft one (U+00AD) in the text, so that a program can join the word again |
| letters apart (000-APP-0422) | each at its place in the line, and nothing between them in the text. A program that takes words by where their letters stand may see blanks between those that are far apart |
| tabs | a space in the text, so that the words on both sides stay apart when they are copied. The dots and lines that lead over it are drawn, and are no part of the text |
| pictures | a JPEG as its file is, with the turn its camera wrote down; a PNG as it is packed, or packed anew if it has alpha or its rows come in passes (interlaced); a GIF, its first picture, a WebP without loss and a BMP packed anew; another WebP as a JPEG of quality 95, since a PDF has no kind for it, and what is clear in it as a mask (000-APP-0391). An EMF or a WMF is there as its outlines and grounds (000-APP-0414), so that it is sharp on paper; its words are outlines too and are not found or copied. One that turns the colours under it (a raster operation such as XOR) is there as dots, 200 an inch, 4 million at most |
| what another program drew | lines and grounds as such, not dots (000-APP-0406); what is seen through by `ca` and `CA` of a graphics state. A `Figure` with its words, as a picture is. The words in it are letters of a font and can be copied and found (000-APP-0407); a link among them leads nowhere |
| links | an address on the network, or a place in the document. One that would run a program (`javascript:` and the like) stays words |
| the list of headings | each under the one before it of a higher level, with its place |
| the number of a heading | words of the heading, on the page, in the tree and in the list of headings (000-APP-0376) |
| a text box | a part of its own (`Div`), before the paragraph it goes with (000-APP-0383) |
| a list of contents | each of its lines leads to its heading, and is an entry of the list (`TOC`, `TOCI`, `Reference`, `Link`); its dots are no part of the text |
| a caption | a `Caption`, with its number among its words |
| a reference | what it says, as words, and a link to the heading or the caption (000-APP-0377) |
| what each part is | a tree of headings, paragraphs, lists, tables, quotes, code, notes and pictures with their words (tagged PDF, ISO 32000-1, 14.8), in the document's order. The heads and feet of pages, a table's head on its later pages, page numbers and lines are marked as no part of the text |
| about the file | the title (that of the document, its first heading, or the file's name), the day it was made, and Russian or English as its language if most small words are of one of them |

Small objects are packed together, and the list of objects is a stream, as PDF has allowed since version 1.5. The file is written
beside the old one while its pages are made, and then takes its place: what is held in memory is a page, the list of the objects and
the tree of what the parts are.

## 3. What is not in it

`write` lists this before it makes the file, and asks (MC-11.5): Save it so, Another name or Cancel.

- What an `.odt` or `.docx` file has and `write` does not draw: formulas, WordArt, and SmartArt.
- Blocks and tags of HTML that have no look here.
- Pictures that are not found or are of another kind, such as an SVG or a TIFF. Their words stand in their place.
- Letters that no font here has: they are a box.
- **The order of Hebrew and Arabic words.** Such letters are set from left to right, which is wrong, and Arabic ones are not joined.

Comments are not in it either. That is said when the file is made, without a question. Of a text with recorded changes
(258-APP-0347) the file has what it is once all of them are accepted.

**Pictures beside the document are read by `write` itself,** not by its worker (MC-11.11): of a JPEG the head, of a PNG its parts, and one
with alpha or in passes, a GIF, a WebP or a BMP is unpacked, and an EMF or a WMF is read record by record. The code is Rust with its bounds checked, and a damaged picture is white where it breaks off.

**What is not claimed.** The file follows ISO 32000-1 as far as the checks below say. It is not a PDF/A or PDF/UA file and does not
say that it is one. It is not signed and has no password.

## 4. How it is checked

- **On the host,** `tests/write_pdf_host.rs` reads each file back with `read`'s own PDF code: that every mark is of one element, that
  the words by the tree are the document's in their order, that no letter stands outside of the margins, that links and headings lead
  where they should, and that each kind of picture is the same dot by dot. Documents of dice go through the same.
- **With other programs,** by hand: 4360 files made of samples in Markdown, `.docx` and `.odt`. The numbers are in
  [knowledge/60](../../knowledge/60-pdf-files-written.md).
- **In QEMU,** `write_pdf_check` of the suite `edit`: a file made there, opened by `read` there, and its list of objects checked.
