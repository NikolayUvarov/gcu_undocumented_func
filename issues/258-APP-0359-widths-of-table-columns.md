# 258-APP-0359 — The columns of a table in `write` have the widths its file says

**Type:** task, tools · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress (2026-12-27) · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.3, MC-11.5, MC-12.1

Part of [258](258-wysiwyg-document-editor.md): its plan has tables. [258-APP-0358](../issues-done/258-APP-0358-looks-of-single-paragraphs.done) named this as what most of the longer files differ by from LibreOffice's pages.

## Problem

The columns of a table are as wide on the pages as their words need, and a table stands at the left. What its file says of that (`w:tblGrid`, `w:tblW`, `w:tcW`, `w:jc` and `w:tblInd` in a `.docx`, the styles of the table and of its columns in an `.odt`) stays in the file and is not shown, and the user can set none of it. In a survey of the real files at hand 470 of 1972 `.docx` files have 774 tables, of which about 29 say no width at all; in 362 `.odt` files 373 of 425 tables say the width of each column.

## Plan

- A table says how wide its columns are, in millimetres or in parts of the text's width, or nothing: then it is as now. It says whether it stands at the left, in the middle or at the right, and how far in or out it begins.
- It is read from `.docx` and `.odt` files and written back there only if it was changed.
- In Markdown it stands in the braces before the table, in a page of ours in its `style` and a `<colgroup>`.
- A dialog for the table at the cursor. Columns that come take their width from the one beside them.
- Pages on the screen and in a PDF take it. The text view stays as it is: there a column is as wide as its words need.

## Acceptance criteria

- Any widths written into any of the formats are read back the same within a tenth of a millimetre or of a per cent, or it is told what is not kept.
- The same for the files of other programs that are at hand; tables that nobody touched keep their bytes, and the parts stay valid by the schema.
- As many pages as LibreOffice makes, or nearer to it than before, for the sample of 430 real files.
- QEMU: the widths set by the dialog, the file saved in each format and opened again.

## Related

- [docs/write/format.md](../docs/write/format.md), [docs/write/docx.md](../docs/write/docx.md), [docs/write/odt.md](../docs/write/odt.md), [docs/write/pages.md](../docs/write/pages.md)
