# 000-APP-0375 — What office files show and `write` does not yet

**Type:** task, tools (`write/`) · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** open · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.5, MC-12.1, MC-12.3

## Problem

[258](../issues-done/258-wysiwyg-document-editor.done) made `write` with all that its criteria ask. `.docx` and `.odt` files have more. `write` keeps what it does not know in the file and says so, but its pages do not show it, and it cannot be made there.

## Plan

Each gets a number of its own when it is taken.

1. **The numbers of headings** ("2.3 Results") that a file's styles give: on the pages, in the text, in a list of contents, in PDF and web pages; and switched on for a document of ours. **Done** (2026-12-30): [000-APP-0376](../issues-done/000-APP-0376-numbers-of-headings.done).
2. **References in the text:** "see Figure 3" that follows the caption's number, a heading's number or its page. **Done** (2026-12-30): [000-APP-0377](../issues-done/000-APP-0377-references-in-the-text.done).
3. **Lists of figures and tables,** made from the captions as a list of contents is from the headings.
4. **Grounds and lines** of paragraphs and cells, and the height of a table's rows. **The tables: written** (2026-12-30), their check in QEMU is left: [000-APP-0378](000-APP-0378-lines-and-grounds-of-tables.md). **The paragraphs: written** (2026-12-30), their check in QEMU is left: [000-APP-0380](000-APP-0380-lines-and-grounds-of-paragraphs.md).
5. **Paragraphs of one kind without room between them** (`w:contextualSpacing`).
6. **Sheets of two sizes** in one document.
7. **Pictures in the middle of a line** with words at both sides, and at a height of their own.
8. **GIF pictures,** and links that lead right when a document is saved in another directory in an office file.

**The order** goes by how many real files have each. Of the files that the tests of `write` read (2026-12-30), 1973 `.docx` and 362 `.odt`:

| What | `.docx` | `.odt` |
|------|------|------|
| tables at all | 471 | 165 |
| (4) lines a table says for itself, or its cells | 181, 148 | 160 |
| (4) a ground of cells | 54 | 57 |
| (4) heights of rows | 229 | 31 |
| (4) words in the middle or at the bottom of a cell | 104 | 31 |
| (4) lines of single paragraphs, a ground | 49, 30 | 1, 6 |
| (7) a picture in a line with words | 46 | 2 |
| (6) sheets of two sizes | 27 | not counted |
| (5) paragraphs that this brings together, outside of lists | 24 | not counted |
| (8) GIF pictures | 23 | 8 |
| (3) a list of figures or tables | 1 | 0 |

So tables came first, then the paragraphs' own lines and grounds; then come 7, 6, 5 and 8, and the lists of figures last.

## Acceptance criteria

- [ ] Each of the eight is done in a task of its own, or said not to be wanted, with the reason.

## Related

[258](../issues-done/258-wysiwyg-document-editor.done) · [docs/write/pages.md](../docs/write/pages.md), section 6
