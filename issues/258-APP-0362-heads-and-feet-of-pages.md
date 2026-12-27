# 258-APP-0362 — Heads and feet of pages in `write`

**Type:** task, tools · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress (2026-12-27) · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.5, MC-12.1, MC-12.3

Part of [258](258-wysiwyg-document-editor.md), whose plan has the page laid out as it will look. A letter's address at the top, a report's name and its page numbers are parts of that look.

## Problem

A page of `write` has its number in the middle of the lower margin, and nothing else can stand in a margin. What a file of another program has there stays in the file and is not shown; `write` says so when it opens it. Of 1973 real `.docx` files 294 have words in the heads or feet of their pages, 174 the page's number and 52 a picture; of 362 `.odt` files 46 have words there. Lists of contents, the other thing the pages do not show, are in 46 and 8.

## Plan

- A document has a head and a foot for its pages: paragraphs like the others, with tab stops, pictures and tables, that stand in the margin above or below the text of each page. The first page and those of even numbers may have their own.
- Among their words may stand the page's number and how many pages there are.
- They are edited in both views: on the pages where they stand, in the text view after the notes. The steps back, the search, the spelling and the recorded changes are those of the rest of the text.
- A head that is higher than its margin moves the text down. How far the head and the foot are from the sheet's edge is said with the paper.
- **This part:** the document, its Markdown file, the pages on the screen and the PDF. `.docx` and `.odt` files, which have them in parts of their own, are the next two parts; until then they stay in those files as they are, and `write` says what a copy will not have.

## Acceptance criteria

- What is set is on every page it is for, and on no other: checked in random documents, with the numbers.
- A Markdown file with heads and feet is read back as it was written; without them nothing changes in a file or in its PDF.
- QEMU: a head and a foot typed on the page, the page's number in it, another first page, saved and opened again, and a PDF.

## Related

- [docs/write/pages.md](../docs/write/pages.md), [docs/write/format.md](../docs/write/format.md), [docs/tools/README.md](../docs/tools/README.md)
