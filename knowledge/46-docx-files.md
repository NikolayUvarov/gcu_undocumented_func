# DOCX files: what of the format a reader of text needs, and how its files are

What [266-APP-0279](../issues-done/266-APP-0279-read-shows-docx-documents.done) learned while writing DOCX for `read` (`read/src/docx.rs`, `making.rs`, and `numbers.rs`, which is `libmind/src/numbers.rs` since 2026-12-26). How such files are changed and written is in [59](59-docx-files-changed-in-place.md). Figures were measured on the host on 2026-12-24 with the code of that task.

## Sources

- **The format:** [ECMA-376](https://ecma-international.org/publications-and-standards/standards/ecma-376/) Part 1, 5th edition (October 2016), "Fundamentals and Markup Language Reference". The archive from ecma-international.org has 43 501 721 bytes, SHA-256 `9d0bcad9cf06054785b03762fcfadbf6bab7e54a5f9d69434e34b7fd464d4129`. Read, not taken into the repository.
- **The files:** the test documents of [LibreOffice 24.2.7.2](https://download.documentfoundation.org/libreoffice/src/24.2.7/) (`libreoffice-24.2.7.2.tar.xz`, 279 885 536 bytes, SHA-256 `f5e9b12cedea211d60fb7cce21bed80483c43321d81977dc76e01fedca4310e5`; MPL-2.0): all 1986 files `.docx`, `.docm` and `.dotx` in its `qa` directories. Fetched for measuring only. Many are reports of bugs with their words replaced by `x`; some are damaged on purpose.
- **What they were compared with:** the text that LibreOffice 24.2.7.2 itself writes of them (`soffice --convert-to "txt:Text (encoded):UTF8"`, without a network). It gave none for 15 of the files that `read` reads.

## The format, as far as text goes

- **A ZIP archive of parts and their links.** `_rels/.rels` names the document, by a link of the kind `…/officeDocument`. The links of a part `word/document.xml` are in `word/_rels/document.xml.rels`: styles, numbering, notes, pictures, and addresses outside (`TargetMode="External"`). The names of parts are a habit, not a rule.
- **There are two names of the same elements:** `http://schemas.openxmlformats.org/wordprocessingml/2006/main` and, in the strict form, `http://purl.oclc.org/ooxml/wordprocessingml/main`. The prefix is `w` in nearly all files, and nothing makes it so.
- **A paragraph (`w:p`) holds runs (`w:r`) of text (`w:t`).** Spaces at both ends of a `w:t` are dropped unless `xml:space="preserve"` is on it, or on the document's first element.
- **Styles are based on one another.** Bold, slanted, struck, hidden and capital letters are *switches* (17.7.3): where the paragraph's style and the characters' style both turn one on, it is off.
- **What a style is** is told by its name: `heading 1`, `Title`, `toc 2`, `Quote` are the same in the files of every language, and only the program shows them translated. The style's own `styleId` is not (`1`, `berschrift1`). An outline level (`w:outlineLvl`) makes a title of any style.
- **A mark at a paragraph's end has properties too.** One that says `w:del` means that the paragraph's end was deleted: it and the next one are one paragraph.
- **How a section begins is said of the section that begins** (`w:sectPr/w:type`, 17.6.22), at its end: whether a page ends after a section is told by the next one's.
- **A part may be there in two ways** (`mc:AlternateContent`): for later programs and for older ones. A reader that takes both shows a text in a frame twice.

### The numbers of lists

They are not in the text. A paragraph names a list and a depth, the list a scheme, the scheme nine levels with a form and a pattern (`%1.%2)`).

- **A level without `w:start` begins at 0** (17.9.25), not at 1.
- **The depth** is the paragraph's own, or else its style's own, or else that of the level which names the style (`w:pStyle`), or else 0.
- **Lists of one scheme go on with one another's numbers.** One with `w:startOverride` begins again, once.
- **A level that was skipped** counts as begun: 1, 1.1.1, then 1.2. The standard does not say so; LibreOffice does it.
- **`russianLower` has 29 letters** (17.18.59): without ё, й, ъ, ь, and *with* ы. After the last come аа, бб.
- **An empty paragraph that only ends a section** has no number in LibreOffice, though it names a list.

### Fields

`w:fldChar` `begin`, what the field says it is (`w:instrText`), `separate`, what it gave last, `end`; or `w:fldSimple` around the latter. Fields stand within one another, over the ends of paragraphs, and may begin inside a deleted part and end outside it. So deletions have to be followed, not passed over. `read` shows what a field gave last and carries nothing out. Of what a field says, it uses:

- `HYPERLINK`, and `REF`, `PAGEREF` and `NOTEREF` with `\h`: links;
- `PAGEREF`: its number is that of a page, which has no meaning here;
- `MACROBUTTON`, `SYMBOL`, boxes and lists of a form: shown by what they say, since they give nothing.

`w:webHidden` marks the numbers of pages in a table of contents, which are not shown where there are no pages. Some programs put it on the whole line, so `read` hides only numbers within a `PAGEREF`.

### Characters of symbol fonts

A character of Symbol, Wingdings or Webdings is stored as `w:sym`, or as a letter of U+F020–F0FF, or as an ordinary letter in a run of that font. Each font has a table of its own: 0x50 is a tick in Wingdings 2 and a pennant in Wingdings. The table of Symbol is [Unicode's](https://www.unicode.org/Public/MAPPINGS/VENDORS/ADOBE/symbol.txt) (SHA-256 `deb78ca840a42931…`). Those of Wingdings, Wingdings 2 and Webdings were checked against LibreOffice's `fontcvt.cxx` and [Alan Wood's tables](https://www.alanwood.net/demos/wingdings.html). `read` shows ticks, boxes, arrows and numbers in circles for what they say, and the rest as `•`.

## What the files gave

- **Of 1986 files 1976 are read**, none with a crash. The ten refused: four encrypted ones, two that are ODT under another name, two of LibreOffice's own list of files that have to fail, one whose archive holds the document under two names, and one with a forged directory, whose document is not a text. One more of the list that has to fail (`EDB-36788-1.docx`) is kept scrambled by LibreOffice's project, as [47](47-doc-files.md) says of others, and is shown as a plain text; unscrambled for a check on the same day, it is read as well. (Corrected 2026-12-24: it was called no archive here.)
- **The words are LibreOffice's.** Of 186 136 words in its texts 3901 are not in `read`'s, in 91 of 1961 files (compared by letters only, for each file as a set with counts). 2883 of them are in the scrambled file. The rest that were looked at are differences by design:
  - LibreOffice's text has what was deleted; `read` leaves it out and says how many places there are;
  - it has the numbers of pages, and numbers spelled out or in the manner of East Asia, Hebrew and Arabic; `read` writes decimals for these;
  - some fields it works out anew; `read` shows what the file has.
- **The numbers of lists** are the same in 1459 of 1687 lines. Most of the others are other bullets (`◦` and `▪` are `•` in `read`), or numbers in those manners. Those left that are real differences:
  - in files with deleted or moved items LibreOffice counts these too, and `read` numbers what is shown;
  - in `tdf141966_chapterNumberTortureTest.docx`, where a title's style and its list disagree about the level, `read` takes the style's;
  - `001.` and longer (`decimal` with zeros in a form for later programs) are shown without the zeros.
- **How long it takes** on the host (x86-64, one core): the largest file (2.0 MB, 128 KB of text, 53 titles) opens in 61 ms, the others looked at in 1 to 6 ms. 200 000 documents made of tags and words as they come, half of them damaged besides, were read in 59 s without a crash and with every place within the document (with checks of overflow on).

## What a file may do to its reader

- **A field without `separate` or `end`** takes everything after it for what it says it is. `read` gives up after the ends of 16 paragraphs.
- **A picture or a diagram beside the text** is written within the word where it is fastened. Shown there, it parts the word. `read` puts it after its paragraph.
- **A table may be the page's frame:** one row of a cell that holds the whole document. So a row is shown on one line only when it has several cells, none longer than 600 bytes nor of more than six paragraphs, and no table within. Otherwise its cells follow one another as paragraphs.
- **An encrypted DOCX is no ZIP.** It is an OLE2 compound file (`D0 CF 11 E0`) with a stream `EncryptedPackage`, as DOC files ([47](47-doc-files.md)) are compound files too.
- **`docProps/core.xml` often names the author of the program's template, not of the text.** `read` takes the author only when there is a title too.

## Not measured

Files straight from Word, Google Docs or WPS that are in no test set; documents of several hundred pages; right-to-left texts; what Word itself shows where it and LibreOffice differ.
