# 000-APP-0375 — What office files show and `write` does not yet

**Type:** task, tools (`write/`) · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** open · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.5, MC-12.1, MC-12.3

## Problem

[258](../issues-done/258-wysiwyg-document-editor.done) made `write` with all that its criteria ask. `.docx` and `.odt` files have more. `write` keeps what it does not know in the file and says so, but its pages do not show it, and it cannot be made there.

## Plan

In the order of how much they are missed. Each gets a number of its own when it is taken.

1. **The numbers of headings** ("2.3 Results") that a file's styles give: on the pages, in the text, in a list of contents, in PDF and web pages; and switched on for a document of ours. **Done** (2026-12-30): [000-APP-0376](../issues-done/000-APP-0376-numbers-of-headings.done).
2. **References in the text:** "see Figure 3" that follows the caption's number, a heading's number or its page.
3. **Lists of figures and tables,** made from the captions as a list of contents is from the headings.
4. **Grounds and lines** of paragraphs and cells, and the height of a table's rows.
5. **Paragraphs of one kind without room between them** (`w:contextualSpacing`).
6. **Sheets of two sizes** in one document.
7. **Pictures in the middle of a line** with words at both sides, and at a height of their own.
8. **GIF pictures,** and links that lead right when a document is saved in another directory in an office file.

## Acceptance criteria

- [ ] Each of the eight is done in a task of its own, or said not to be wanted, with the reason.

## Related

[258](../issues-done/258-wysiwyg-document-editor.done) · [docs/write/pages.md](../docs/write/pages.md), section 6
