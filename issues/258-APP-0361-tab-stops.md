# 258-APP-0361 — Tab stops in `write`, in its files, on its pages and on its ruler

**Type:** task, tools · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress (2026-12-27) · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.3, MC-11.5, MC-12.1

Part of [258](258-wysiwyg-document-editor.md): its plan has rulers for indents and tab stops. The ruler came with [258-APP-0360](../issues-done/258-APP-0360-a-ruler-above-the-pages.done).

## Problem

A tab in a text is a space as wide as a letter is high, whatever the file says. A letter's date at the right edge, a form's lines to fill in, a table of contents with dots before its page numbers stand anywhere on our pages. In 1972 real `.docx` files there are 3078 tabs in 123 files, and 162 files have paragraphs with stops of their own; in 362 `.odt` files 139 tabs in 26 files.

## Plan

- A paragraph has stops of its own: how far each is from where the text begins, whether the words behind the tab begin, end or stand in the middle there, or have their decimal sign there, and what fills the way: dots, dashes, a line. Behind the last of them there is a stop at equal distances, which the document says.
- They are read from `.docx` and `.odt` files, with what the styles say, and written back only where they were changed; kept in Markdown in braces and in our web pages.
- On the pages and in a PDF a tab goes to its stop; the lines of a paragraph with tabs end by it.
- Tab types one outside of lists and tables; Ctrl+Tab anywhere. A dialog has the stops in words. On the ruler each has a sign: a press on an empty place puts one, it is moved by the mouse, and drawn away it is gone.

## Acceptance criteria

- The words behind a tab stand where the stop says, for each of the kinds, in random documents and beside LibreOffice in real files.
- Stops of real `.docx` and `.odt` files changed in `write` are read back as set; files opened and saved are as they were.
- QEMU: a stop put by the mouse and one by the dialog, words behind tabs, and the file saved.

## Related

- [docs/write/pages.md](../docs/write/pages.md), [docs/write/format.md](../docs/write/format.md), [docs/tools/README.md](../docs/tools/README.md)
