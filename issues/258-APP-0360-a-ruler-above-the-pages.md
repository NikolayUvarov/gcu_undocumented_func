# 258-APP-0360 — A ruler above the pages of `write`, and lines of tables moved by the mouse

**Type:** task, tools · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress (2026-12-27) · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-12.1

Part of [258](258-wysiwyg-document-editor.md): its plan has rulers for indents and tab stops. When the pages came ([258-APP-0344](../issues-done/258-APP-0344-the-pages-on-the-screen.done)) there were no indents to move. Now paragraphs have them ([258-APP-0358](../issues-done/258-APP-0358-looks-of-single-paragraphs.done)), the paper its margins ([258-APP-0354](../issues-done/258-APP-0354-the-documents-own-paper.done)) and tables their columns ([258-APP-0359](../issues-done/258-APP-0359-widths-of-table-columns.done)).

## Problem

Margins, indents and the widths of columns are numbers in dialogs. Whoever sets a page wants to see where a line begins and to move it there, and has to try numbers instead.

## Plan

- A ruler above the pages, in millimetres: the margins of the paper, the indents of the paragraph at the cursor and the edges of its table's columns. It can be hidden, and that is kept with the other settings.
- Each of them is taken by the mouse and moved; a line over the pages shows where it would be, and the numbers are said. The document changes once, when it is let go, as one step that can be undone; a key gives it up.
- The lines between and beside a table's columns are moved on the page itself too.
- A press on a sign of the ruler that moves nothing opens the dialog with the numbers.
- Tab stops are another task: the document has none yet.

## Acceptance criteria

- What is moved is afterwards where it was shown, and undone it is the document before, for random documents.
- The other ways to press on a page do what they did: a press beside a line of a table puts the cursor.
- QEMU: an indent, a margin and a table's column moved by the mouse, and the file saved.

## Related

- [docs/write/pages.md](../docs/write/pages.md), [docs/tools/README.md](../docs/tools/README.md)
