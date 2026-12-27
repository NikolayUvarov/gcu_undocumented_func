# 258-APP-0358 — Single paragraphs in `write` have room, lines and indents of their own

**Type:** task, tools · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress (2026-12-27) · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.3, MC-11.5, MC-12.1

Part of [258](258-wysiwyg-document-editor.md): its plan has indents, the height of lines and room between paragraphs. [258-APP-0355](../issues-done/258-APP-0355-how-each-kind-looks.done) gave them to whole kinds, [258-APP-0357](../issues-done/258-APP-0357-letters-and-sizes-of-words.done) gave words looks of their own.

## Problem

A paragraph looks as its kind does. What it says itself in a `.docx` or `.odt` file (room, lines, indents), and what its style has if that is not the one of its kind, stays in the file and is not shown. In a survey of 1949 real files room or lines were said by the paragraphs themselves for 30 % of the text, and indents for 12 %.

## Plan

- A paragraph has a look of its own beside its kind: only what differs from the kind's. It follows the kind in the rest.
- It is read from what a paragraph says in `.docx` and `.odt` files and from styles that are not the kind's, and written back there into the paragraph alone.
- In Markdown it stands in the braces before the block, in a web page in its `style`.
- A dialog for the paragraphs selected, with the fields of "How each kind looks", and keys for indents.
- Pages on the screen and in a PDF take it; so does the paper's ruler in the graphical view, if it proves useful.

## Acceptance criteria

- Any of these looks written into any of the formats are read back the same, or it is told what is not kept.
- The same for the files of other programs that are at hand; paragraphs that nobody touched keep their bytes, and the parts stay valid by the schema.
- As many pages as LibreOffice makes, or nearer to it than before, for the sample of 430 real files.
- QEMU: a paragraph set in and spaced by the dialog, saved in each format and opened again.

## Related

- [docs/write/format.md](../docs/write/format.md), [docs/write/docx.md](../docs/write/docx.md), [docs/write/pages.md](../docs/write/pages.md)
- [knowledge/59](../knowledge/59-docx-files-changed-in-place.md): how styles make a text look
