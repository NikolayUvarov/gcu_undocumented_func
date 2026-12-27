# 258-APP-0363 — Heads and feet of `.docx` files in `write`

**Type:** task, tools · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress (2026-12-27) · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.5, MC-12.1, MC-12.3

Part of [258](258-wysiwyg-document-editor.md). [258-APP-0362](../issues-done/258-APP-0362-heads-and-feet-of-pages.done) gave the documents of `write` heads and feet; this part reads and writes those of Word's files.

## Problem

A `.docx` file has the heads and feet of its pages in parts of their own (`word/header1.xml`). `write` keeps them as they are, says that there are some, and shows none. Of 1973 real files 294 have words in them, 174 the page's number and 52 a picture. A document made here loses its own when it is saved as `.docx`.

## Plan

- **Read:** the heads and feet of the section that most of the text is in, as with its paper; those of the first page (`w:titlePg`) and of even pages (`w:evenAndOddHeaders`); the fields `PAGE` and `NUMPAGES`; how far they stand from the paper's edge. Where Word shows an empty head because the file names none, it is empty here too. What other sections have beside is told.
- **Shown** on the pages and in a PDF as those of any document. A file without a foot shows no number at its pages, as in Word.
- **Written:** a head that was changed goes into its part, whose other blocks keep their bytes; one that was made gets a part, its relation and its reference; what is not changed stays byte for byte.
- `.odt` files are the next part.

## Acceptance criteria

- Real files: what `write` shows in the margins is what LibreOffice shows there, on the first three pages, or the difference is explained.
- Real files opened and saved without a change are the same; a word put into a head is there again and nothing else is another.
- Random documents with heads and feet go through a `.docx` file and come back.
- QEMU: a file of Word's kind with a head and a numbered foot opened, its head changed, saved, and opened again.

## Related

- [docs/write/docx.md](../docs/write/docx.md), [docs/write/pages.md](../docs/write/pages.md), [knowledge/59](../knowledge/59-docx-files-changed-in-place.md)
