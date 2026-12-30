# 258-APP-0364 — Heads and feet of `.odt` files in `write`

**Type:** task, tools · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress (2026-12-30) · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.5, MC-12.1, MC-12.3

Part of [258](258-wysiwyg-document-editor.md). [258-APP-0363](../issues-done/258-APP-0363-heads-and-feet-of-docx-files.done) did this for Word's files; this part is about those of OpenDocument.

## Problem

An `.odt` file has the heads and feet of its pages in its page styles (`style:master-page` in `styles.xml`). `write` keeps them as they are, says that there are some, and shows none. Of 362 real files 46 have words in them. A document made here loses its own when it is saved as `.odt`.

## Plan

- **Read:** `style:header`, `style:footer`, and those of the first page and of even pages (`-first`, `-left`), of the page style that the document's paper comes from; the page style that the first page has, if it goes over to that one (`style:next-style-name`); `text:page-number` and `text:page-count`; the room between them and the text, and how far they stand from the paper's edge. What other page styles have beside is told.
- **Shown** on the pages and in a PDF as those of any document. An `.odt` file shows no number that is not in it either.
- **Written:** what was changed goes into `styles.xml`, whose other parts keep their bytes; one that was made gets its place in the page style and a room of its own; its automatic styles stand in `styles.xml` and not in `content.xml`.

## Acceptance criteria

- Real files: what `write` shows in the margins is what LibreOffice shows there, on the first three pages, or the difference is explained.
- Real files opened and saved without a change are the same; a word put into a head is there again and nothing else is another.
- Random documents with heads and feet go through an `.odt` file and come back, and the files are valid by OpenDocument's schema.
- QEMU: a file of LibreOffice's kind with a head and a numbered foot opened, its head changed, saved, and opened again.

## Related

- [docs/write/odt.md](../docs/write/odt.md), [docs/write/pages.md](../docs/write/pages.md), [knowledge/58](../knowledge/58-opendocument-texts-changed-in-place.md)
