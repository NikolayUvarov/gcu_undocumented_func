# 266 — A reader for texts and books: plain text, FB2, EPUB, PDF, DOC and DOCX

**Type:** main task, tools · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (stages 1 to 5 done, 2026-12-25; 6 left) · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-3.1, MC-5.1, MC-11.3, MC-11.4, MC-11.5, MC-11.11, MC-12.1, MC-12.3

**Recorded by:** the tools track, 2026-12-13, at the maintainer's request: a text reader, and a reader of books in FB2, EPUB, PDF, DOC and DOCX.

## Problem

MIND Core can show a file, but it cannot read a book.
- `view` (`docs/tools/README.md` section 4.3) is a viewer: text with wrap and search, and hex. Large files are read by offset.
  - It has no pages, no remembered place and no bookmarks.
  - It reads only UTF-8: a Russian text in Windows-1251 or KOI8-R shows as mojibake.
- No program reads a book's format.
  - The WYSIWYG editor [258](258-wysiwyg-document-editor.md) plans DOCX import after ODT, and PDF only as export. It is an editor, it is P3, and it waits for scalable fonts.
- What exists to build on, in `libmind`:
  - `zip` and `inflate`, for EPUB and DOCX;
  - `html`, a safe reducer of HTML to text, for EPUB's XHTML;
  - `png` and `jpegdec`, for a book's pictures;
  - `tui`, for a screen in the console and in a `wm` window.

## Plan

**One program, `read`.**
- It is started as `read <file>`, from `fm` (Enter on a book) and from `wm`'s menu.
- It runs in the console or in a `wm` window.
- It gets the book's file through its VFS scope alone, read-only (MC-3.1), and writes only to its own `data/apps/read/`.

**The formats are adapters, each its own parser** (MC-11.3, MC-11.11).
- **What an adapter gets:** the bytes of one file and a memory quota (MC-11.4). It returns a typed document: text runs with their style, headings, paragraphs, lists, tables as text, notes, pictures by reference and the table of contents.
- **What an adapter never gets:** a file system, the network or a device.
- **Malformed input** is refused with a reason, or shown with what was lost named (MC-11.5), never as silence or a crash.
- **One model for all formats:** a book's place is the same in every format: its chapter and its character offset.

**In order:**
1. **Plain text.**
   - **The reader's screen:** pages that fit the screen, the place kept per book and restored at the next open, bookmarks, search, go to a percent.
   - **Encodings:** UTF-8, UTF-16 with a BOM, Windows-1251, KOI8-R and CP866, guessed from the bytes and chosen by hand.
   - **Hyphenation** for Russian and English. `view`'s text mode stays as it is.
2. **FB2** (FictionBook 2, XML, also `.fb2.zip`):
   - the description (title, author, annotation), sections and titles, emphasis, epigraphs and poems;
   - notes as links, and the binary pictures (PNG and JPEG) shown in `wm`.

   A bounded XML reader is a new `libmind` module, host-tested on malformed input.
3. **EPUB** 2 and 3 (ZIP with XHTML):
   - the container and the package (`content.opf`), the spine, the table of contents (NCX or the EPUB 3 navigation document);
   - XHTML through a structural reducer of `html`'s kind, with CSS only for emphasis and alignment, and pictures;
   - no scripts and no remote resources (MC-11.5).

   A book with Adobe or other DRM is refused by name.
4. **DOCX** (Office Open XML) and **DOC** (Word 97–2003, the OLE2 compound file):
   - DOCX: `word/document.xml` through `zip`, with its paragraphs, styles as emphasis and headings, tables, footnotes and pictures;
   - DOC: the compound file's directory, the text from the piece table, paragraph and character runs, and pictures where the file holds them;
   - fields, macros and embedded objects are listed, never run.

   DOCX's model is shared with 258's import, whichever comes first.
5. **The page view in `wm`:** proportional fonts, justified lines, a book's own fonts where present, two pages on a wide screen, pictures in their place. It needs scalable fonts and shaping, the stage shared with 256 and 258.
6. **PDF:**
   - the cross-reference table and streams, `Flate` decoding, the page tree, content streams drawn as text and paths;
   - embedded TrueType, CFF and Type 1 fonts, and pictures (JPEG; Flate-compressed images);
   - a text layer for search;
   - encrypted files refused by name unless they open with an empty password.

   PDF is a page format: it is shown as pages, zoomed and moved, with a reflowed text view where its text allows. JavaScript, forms that act and embedded files are never run.

**Budgets.**
- The reader's memory is its own quota (MC-5.1). A book larger than it is opened chapter by chapter, never failing silently.
- An adapter's time on one file is bounded and reported.

## Progress

- **Stage 1, plain text:** done on 2026-12-24, [266-APP-0274](../issues-done/266-APP-0274-read-shows-plain-texts-by-pages.done). `read` shows texts in the five encodings by pages, with the place and the marks of each text kept in `system/own/read/`, words found and broken. The formats to come give the same `Book` (`read/src/book.rs`): chapters of paragraphs, a place as a chapter and a character. Left of it: AArch64 in QEMU, a real machine.
- **Stage 2, FB2:** the book without its pictures done on 2026-12-24, [266-APP-0275](../issues-done/266-APP-0275-read-shows-fb2-books.done): the description, titles, tones, verse, epigraphs, notes, links and contents, from a file or a ZIP archive, through `mind::xml`, a bounded XML reader. The model of `read/src/book.rs` has what EPUB and DOCX need of these.
  - The pictures and the cover done on 2026-12-24, [266-APP-0276](../issues-done/266-APP-0276-the-pictures-of-fb2-books-in-read.done): in their own pixels, since stage 5 in a `wm` window too. Progressive JPEGs are read whole since [266-APP-0277](../issues-done/266-APP-0277-progressive-jpeg-read-whole.done).
- **Stage 3, EPUB:** done on 2026-12-24, [266-APP-0278](../issues-done/266-APP-0278-read-shows-epub-books.done): versions 2 and 3, from the container to the notes, with the emphasis and alignment of style sheets; protected books refused by name.
  - What a page of text needs beside a parser is now in modules of `read` that the next adapters use: `flow.rs` (blocks from pieces of text, the page of a book's description, pictures) and `archive.rs` (the files of a ZIP archive).
  - The font had no letters of the old Russian spelling and none of Latin beyond Latin-1, so such books showed boxes in their place. Since round 257 it has them, Greek and the small figures as well ([000-KRN-0437](../issues-done/000-KRN-0437-more-letters-in-mind-mono-16.done), at APP's request).
- **Stage 4, DOCX:** done on 2026-12-24, [266-APP-0279](../issues-done/266-APP-0279-read-shows-docx-documents.done): styles, numbered lists, tables, notes, fields, frames, formulas and pictures; macros, objects and what was deleted named, never run. All 1986 DOCX files of LibreOffice 24.2.7.2's tests gone through and compared with its own text.
  - A document is made into one of XHTML by `making.rs` and `numbers.rs`, which DOC's adapter uses too, and shown by EPUB's code (`documents.rs`).
- **Stage 4, DOC:** done on 2026-12-24, [266-APP-0280](../issues-done/266-APP-0280-read-shows-doc-documents.done): Word 97 to 2003, with what DOCX has; Word 6, 95 and earlier refused by name. All 338 DOC files of the same tests gone through and compared.
- **The whole suites on all of it** (2026-12-24, merged with `main` of round 257 and with 257-APP-0287; QEMU x86-64 without KVM, 4 CPUs): `edit`, `tools`, `shell`, `tablet`, `wm`, `audio`, `vfs`, `store`, `normal` and `cameras` pass. No task of this issue had run them all.
- **Scalable fonts and shaping,** which stages 5 and 6 waited for, are in libmind since 2026-12-25 ([256-APP-0324](../issues-done/256-APP-0324-scalable-fonts-in-libmind.done)).
- **Stage 5, the page view:** done on 2026-12-25 but for a book's own fonts, [266-APP-0325](../issues-done/266-APP-0325-read-sets-its-pages-in-fonts.done): pages set in PT Serif with both edges even, two on a wide screen, in a `wm` window or on a screen of their own; the size and the paper chosen.
  - The fonts that an EPUB book brings: done on 2026-12-25, [266-APP-0326](../issues-done/266-APP-0326-read-uses-the-fonts-a-book-brings.done), hidden ones and WOFF 1.0 too; F sets the book in the reader's fonts.
- **Stage 6, PDF:** the pages are shown since 2026-12-25; what is left is their text.
  - Files opened ([266-APP-0328](../issues-done/266-APP-0328-pdf-files-opened.done)) and compared with `pdfinfo`; pages drawn ([0329](../issues-done/266-APP-0329-pdf-pages-drawn.done), [0330](../issues-done/266-APP-0330-pictures-and-shadings-of-pdf-pages.done)) and compared with `pdftoppm`; scanned pages packed as fax, JBIG2 and JPEG 2000 ([0333](../issues-done/266-APP-0333-fax-jbig2-and-jpeg-2000.done)).
  - `read` shows them ([0331](../issues-done/266-APP-0331-read-shows-pdf-files.done)): sizes, turns, contents, links, marks, passwords. A page in QEMU is compared with its expected picture.
- **Next:** 266-APP-0332, the text of PDF pages: words found, and the text set anew where it allows.

## Acceptance criteria

- **Host tests for each adapter** on a stated corpus, with what was kept and what was named as lost:
  - texts in the five encodings;
  - FB2 and EPUB books in the public domain (for example from Project Gutenberg and Wikisource), with their sources and licences recorded in THIRD_PARTY.md;
  - DOCX and DOC files from LibreOffice's test documents;
  - PDFs of their own making plus a stated public set.
- **Fuzzing:** each adapter on mutated inputs with no crash and no overrun of its quota.
- **A QEMU suite `read`:**
  - a text in Windows-1251 opened and read on;
  - the place kept across a restart;
  - an FB2 and an EPUB with their tables of contents;
  - a DOCX's table;
  - a PDF page compared with its expected picture, once stage 6 is done.
- **Docs:** a section in `docs/tools/README.md` and `README_RU.md`, and `read --help`.

## Related

[256](256-graphical-web-browser-current-standards-only.md) and [258](258-wysiwyg-document-editor.md) (scalable fonts and shaping), [257](../issues-done/257-full-text-editor.done) (the text editor), [255](../issues-done/255-text-web-browser.done) (`www`, `html`'s reducer), `view` (`docs/tools/README.md` section 4.3).
