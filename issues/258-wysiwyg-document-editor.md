# 258 — A WYSIWYG document editor

**Type:** main task, tools · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** open · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-3.1, MC-4.1, MC-11.3, MC-11.5, MC-11.11, MC-12.1, MC-12.3

**Recorded by:** the tools track, 2026-10-23, at the maintainer's request: the editor in two variants, a text one ([257](../issues-done/257-full-text-editor.done)) and a WYSIWYG one. This is the WYSIWYG one.

## Problem

- **No program on MIND Core edits a formatted document:** headings, emphasis, lists, tables, images, page layout and print.
- **`edit` edits plain text.** Today a document is written as Markdown and read as text.
- **A WYSIWYG editor shows the document as it will look.**
  - In a `wm` window, the text in its fonts, sizes and styles, and the pages with their margins.
  - In the console, a text view that keeps the structure (headings, emphasis as colour, lists, tables) for machines without a graphical screen.

## Plan

**The program `write`** (its name is the maintainer's to change).

**1. The document model and its file.** Done as [258-APP-0338](../issues-done/258-APP-0338-a-document-and-its-file.done): Markdown, with signs of ours where it has none ([docs/write/format.md](../docs/write/format.md)). A row of paragraphs with their containers was taken in place of a tree.

- **A tree of blocks:**
  - paragraphs, headings (six levels), lists (nested, numbered and not, with checkboxes);
  - block quotes, code blocks, horizontal rules;
  - tables (cells that hold blocks, merged cells), images with captions, page breaks, footnotes.
- **Inline runs:** bold, italic, underline, strike, code, links, a colour and a highlight, sub- and superscript.
- **Named styles** (Title, Heading 1–6, Body, Quote, Code) that blocks refer to, so that a document's look changes in one place.
- **Its own file:** a text format that diffs well and that `edit` can open.
  - The choice is made on a design page: CommonMark with a stated set of extensions (GFM tables, footnotes, attributes for styles) or a small structured format of its own.
  - The format carries its version (MC-4.1).
- **Import and export** through converters, each a separate program in a parser session (MC-11.3, MC-11.11):
  - **Markdown:** both ways.
  - **HTML:** export, and import of the subset the model holds.
  - **OpenDocument Text (`.odt`, ISO/IEC 26300):** both ways, the subset the model holds; what is lost on import is listed to the user, never dropped silently (MC-11.5).
  - **Office Open XML (`.docx`, ISO/IEC 29500):** the same, after `.odt`.
  - **PDF:** export only, with the fonts embedded.

**2. The text view (console and `wm`'s text windows).** Done as [258-APP-0339](../issues-done/258-APP-0339-write-a-program-with-its-text-view.done). Emphasis is shown by colours, as the screen's font has one weight; Ctrl+U is undo, as in `edit`, so underlined is Alt+U.

- On `mind::tui`: headings in colour and capitals, emphasis by attributes (bold, underline, inverse), lists and tables drawn with box characters, images as `[image: caption]`.
- **Editing** as in `edit`: the same keys for movement, selection, the clipboard, undo, search.
- **Formatting** by the menu and by keys (Ctrl+B, Ctrl+I, Ctrl+U, Ctrl+1…6 for headings, Ctrl+L for lists).

**3. The graphical view (a `wm` pixel window).**

- The page laid out with its margins, fonts and sizes.
  - Line breaking (UAX #14) and hyphenation for Russian and English.
  - Scalable fonts and shaping, shared with 256's text stack: in libmind since 2026-12-25 ([256-APP-0324](../issues-done/256-APP-0324-scalable-fonts-in-libmind.done)).
- **Views:** a zoom and a page view, a continuous view.
- **Rulers** for indents and tab stops; the cursor and the selection in pixels; the mouse.
- **Images** placed inline or floated, resized by their handles.
- **Printing** to PDF; to a printer when the system has one (a separate task).

**4. Review.**

- Comments in the margin.
- Tracked changes, accepted or rejected.
- A word and character count; spell checking (shared with 257).

## Progress

| Task | What | State |
|---|---|---|
| [258-APP-0338](../issues-done/258-APP-0338-a-document-and-its-file.done) | the document, its file, a page of HTML | done (2026-12-25) |
| [258-APP-0339](../issues-done/258-APP-0339-write-a-program-with-its-text-view.done) | the program with its text view: editing, looks, lists, tables, files | done (2026-12-25) |
| [258-APP-0340](../issues-done/258-APP-0340-documents-not-saved-come-back.done) | text that was not saved comes back, and the page's colours and width are kept | done (2026-12-25) |
| [258-APP-0341](../issues-done/258-APP-0341-opendocument-texts-both-ways.done) | `.odt` both ways, files read by a worker with their bytes alone ([000-KRN-0448](../issues-done/000-KRN-0448-one-worker-for-a-program-that-asks.done)) | done (2026-12-26) |
| [258-APP-0342](../issues-done/258-APP-0342-word-texts-both-ways.done) | `.docx` both ways, and F4 on a document in `fm` | done (2026-12-26) |
| [258-APP-0343](../issues-done/258-APP-0343-pdf-with-the-fonts-in-it.done) | a document as pages, and PDF with its fonts in it | done (2026-12-26) |
| [258-APP-0344](../issues-done/258-APP-0344-the-pages-on-the-screen.done) | the graphical view: the PDF's pages on the screen, edited there, with sizes and pictures drawn larger (no rulers: there are no indents to move) | done (2026-12-26) |
| [258-APP-0345](../issues-done/258-APP-0345-spelling-in-write.done) | spelling, with `edit`'s dictionaries, marked in the text and on the pages | done (2026-12-26) |
| [258-APP-0346](../issues-done/258-APP-0346-comments-in-write.done) | comments with answers, beside the text and the pages, in all three kinds of files | done (2026-12-26) |
| [258-APP-0347](../issues-done/258-APP-0347-tracked-changes-in-write.done) | tracked changes in all three kinds of files: seen, accepted, taken back | done (2026-12-26) |
| [258-APP-0348](../issues-done/258-APP-0348-changes-recorded-while-editing.done) | what is done here recorded as a change, with a switch that all three kinds of files keep | done (2026-12-26) |
| [258-APP-0349](../issues-done/258-APP-0349-inner-lists-of-odt-files-that-go-on.done) | the numbers of inner lists that go on in `.odt` files | done (2026-12-26) |
| [258-APP-0350](../issues-done/258-APP-0350-pictures-go-into-the-files.done) | pictures inside the `.odt` and `.docx` files that are saved, and along from one kind into the other | done (2026-12-26) |
| [258-APP-0351](../issues-done/258-APP-0351-pictures-go-along.done) | pictures along in a copy into another document, and beside a Markdown text | done (2026-12-26) |
| [258-APP-0352](../issues-done/258-APP-0352-pictures-as-large-as-their-file-says.done) | pictures as large as their file says | done (2026-12-26) |
| [258-APP-0353](../issues-done/258-APP-0353-web-pages-opened.done) | web pages opened as documents | done (2026-12-26) |
| [258-APP-0354](../issues-done/258-APP-0354-the-documents-own-paper.done) | the document's own paper: its size, which way it lies and its margins | done (2026-12-26) |
| [258-APP-0355](../issues-done/258-APP-0355-how-each-kind-looks.done) | how each kind of paragraphs looks, in one place: on the pages, in Markdown, web pages and PDF | done (2026-12-26) |
| [258-APP-0356](../issues-done/258-APP-0356-styles-of-office-files.done) | `.docx` and `.odt` files look as their styles say, and are changed there | done (2026-12-27) |
| [258-APP-0357](../issues-done/258-APP-0357-letters-and-sizes-of-words.done) | words have letters and a size of their own, in all files and on the pages | done (2026-12-27) |
| [258-APP-0358](../issues-done/258-APP-0358-looks-of-single-paragraphs.done) | single paragraphs have room, lines and indents of their own, in all files and on the pages | done (2026-12-27) |
| [258-APP-0359](../issues-done/258-APP-0359-widths-of-table-columns.done) | the widths of a table's columns, and where it stands, in all files and on the pages | done (2026-12-27) |
| [258-APP-0360](../issues-done/258-APP-0360-a-ruler-above-the-pages.done) | a ruler for margins, indents and columns, and lines of tables moved by the mouse | done (2026-12-27) |
| [258-APP-0361](../issues-done/258-APP-0361-tab-stops.done) | tab stops in the files, on the pages and on the ruler | done (2026-12-27) |
| [258-APP-0362](../issues-done/258-APP-0362-heads-and-feet-of-pages.done) | heads and feet of pages, with the page's number and how many there are | done (2026-12-27) |
| [258-APP-0363](../issues-done/258-APP-0363-heads-and-feet-of-docx-files.done) | those of `.docx` files, shown and changed | done (2026-12-30) |
| [258-APP-0364](../issues-done/258-APP-0364-heads-and-feet-of-odt-files.done) | those of `.odt` files, shown and changed | done (2026-12-30) |
| [258-APP-0366](../issues-done/258-APP-0366-a-list-of-contents.done) | a list of contents made from the headings, on the pages, in Markdown, PDF and web pages | done (2026-12-30) |
| [258-APP-0367](../issues-done/258-APP-0367-lists-of-contents-of-office-files.done) | the lists of contents of `.docx` and `.odt` files: on the pages, changed, and made anew in the file | done (2026-12-30) |
| [258-APP-0371](../issues-done/258-APP-0371-pictures-at-the-edge-of-the-text.done) | pictures at the left or the right edge of the text with the words beside them, in all files | done (2026-12-30) |
| [258-APP-0372](../issues-done/258-APP-0372-captions-with-numbers.done) | captions of pictures and tables with numbers that follow the text, in all files | done (2026-12-30) |

## Acceptance criteria

- **Host tests:**
  - the model's operations and undo;
  - the file format's round trip;
  - the converters on a stated corpus (sample `.odt` and `.docx` files from their standards' test suites or LibreOffice's, with what was kept and what was listed as lost).
- **QEMU suites:** a document made in the text view, saved, reopened, exported to Markdown, HTML and PDF; in the graphical view, a page compared with its expected picture.
- **Docs:** `docs/tools/README.md` and `README_RU.md`.

## Related

[257](../issues-done/257-full-text-editor.done) (the text editor: keys, search, spell checking), [256](256-graphical-web-browser-current-standards-only.md) (fonts and shaping), [259](../issues-done/259-spreadsheet.done) (tables, and a sheet embedded in a document).
