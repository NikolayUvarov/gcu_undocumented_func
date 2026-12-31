# 000-APP-0384 — Sheets of two sizes in one document of `write`

**Type:** task, tools (`write/`) · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress (since 2026-12-31) · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.5, MC-12.1, MC-12.3

## Problem

The sixth point of [000-APP-0375](000-APP-0375-what-office-files-show-and-write-does-not.md). A document of `write` has one paper. A wide table on a page that lies on its side, between pages that stand, cannot be made, and a file that has one is shown on the paper that most of its text is on.

Of 1973 real `.docx` files (counted 2026-12-31) 170 have several sections. In 100 of them a section begins a page, and `write` shows none of these pages begin there. In 50 such pages have another size or other margins. None of 362 real `.odt` files has kinds of pages with other sizes or margins.

## Plan

1. **In the document:** a paragraph that begins a page may bring another paper, which holds until the next such one.
2. **On the pages:** each has the sheet of its part of the document, on the screen and in a PDF; heads and feet are as wide as it.
3. **By hand:** the dialog of the paper says what it is for: the whole document, this part, from here on, or what is selected. The ruler moves the margins of the part it shows.
4. **In the files:** Markdown, `.docx` (sections), `.odt` (kinds of pages). What nobody changed stays as it is. A section that begins a page does so in `write` too.

## Progress

2026-12-31: points 1 to 3 are written, and of point 4 Markdown and `.docx`. An `.odt` file does not have the sheets of parts yet, and `write` does not say so.

## Acceptance criteria

- [ ] Host tests: random documents with several papers become the same in each kind of file and out of it again; what is done with them is undone; the pages after changes are those of a document set anew.
- [ ] Real files: left as they are and written anew without a loss; the pages of those with several sections beside LibreOffice's.
- [ ] In QEMU: a page on its side in the middle of a document by the dialog, seen on the screen dot by dot, and what the files have.
- [ ] The pages in `docs/write/` and `docs/tools/` say what is there and what is not.

## Related

[258-APP-0354](../issues-done/258-APP-0354-the-documents-own-paper.done) (the paper of a document), [258-APP-0363](../issues-done/258-APP-0363-heads-and-feet-of-docx-files.done) (heads and feet of sections).
