# 000-APP-0378 — Lines, grounds and heights of tables in `write`

**Type:** task, tools (`write/`) · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress: written and tested on the host; its check in QEMU is to be run · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.5, MC-12.1, MC-12.3

## Problem

The part about tables of the fourth point of [000-APP-0375](../issues/000-APP-0375-what-office-files-show-and-write-does-not.md). `write` draws the same grey grid around all cells, and shade behind a head. Of 774 tables in 470 `.docx` files 660 have lines of another kind or none, 229 have cells with a ground, and 639 rows a height of their own. The pages of such a file looked otherwise than in Word, and none of it could be made in `write`.

## Plan

1. **What a cell has:** four lines, each with a thickness, a kind and a colour; a ground; where its words stand; the room around them. A row has a height: the least, or exactly so high. Neighbours share the line between them.
2. **On the pages, in a PDF, on the screen and in a web page** cells are drawn so.
3. **In the files:** words in braces in Markdown; in `.docx` what the table's style, the table, the row and the cell say, one over the other; in `.odt` the styles of the table, its rows and cells. Only cells that were changed are written anew.
4. **"Lines and grounds" in the menu Table:** for a cell, its row, its column, those selected or the whole table.

## Acceptance criteria

- [x] Host tests: what any looks of any cells become in each kind of file and out of it again; steps back; rows that go over pages.
- [x] Real files: left as they are and written anew without a loss; their pages beside LibreOffice's.
- [ ] In QEMU: a table's looks changed by the dialog, seen on the page dot by dot, and what the files have.
- [x] The pages in `docs/write/` and `docs/tools/` say what is there and what is not.

## What is done

**For the user:** "Lines and grounds" in the menu Table. [docs/tools/README.md](../docs/tools/README.md), section 4.23.

**In the program:**

- `write/src/walls.rs`: what a cell has, the words for it, and which of two lines that meet is seen. `write/src/walling.rs`: the dialog.
- `write/src/pages/table.rs`, `paging.rs`: the lines of a table on a page, the heights of its rows, and where it may be parted. `desk/`, `pdf/`, `hypertext.rs`, `web/`: where they are shown.
- `write/src/docx/cells.rs`, `write/src/odt/cells.rs`: what a file says of a cell in all of its places, and what is to be written for it to look otherwise.
- `write/src/blocks.rs`: a `::: table` in Markdown whose rows have fewer cells than the longest gets the missing ones, empty. Until now it had holes there, which `.docx` files cannot have.
- `write/src/odt/spread.rs`: columns whose widths are said as parts alone. `write/src/tables.rs`: the widths of columns that are as wide as their words, guessed better for other programs, from the breadth of letters and the size.
- `write/src/packed.rs`: its form is 19.

What the rules are is in [docs/write/format.md](../docs/write/format.md), [docx.md](../docs/write/docx.md), [odt.md](../docs/write/odt.md), [pages.md](../docs/write/pages.md) and [web.md](../docs/write/web.md). What real files have and what LibreOffice makes of them is in [knowledge/59](../knowledge/59-docx-files-changed-in-place.md) and [knowledge/58](../knowledge/58-opendocument-texts-changed-in-place.md), "Lines, grounds and heights of tables".

**Tested here** (2026-12-30, x86-64):

- **`tests/write_walls.rs`, `write_docx_walls.rs` and `write_odt_walls.rs`** (parts of the host tests of `write`): any looks of any cells in each kind of file and out of it again; what a style, a table, a row and a cell say one over the other; lines between neighbours; rows with a height, on pages too; the dialog; steps back; rows with fewer cells than others.
- **All nine host tests of `write`** pass, 369 in all, without warnings. Longer rounds of random documents: 60 000 in Markdown, 20 000 `.docx` and 15 000 `.odt`. Two seeds of the `.odt` tests fail, 2273 and 7876, and both do so with the program before this change too.
- **Real files.** 1969 of 1971 `.docx` files stay as they were, and 1966 are the same after they were written anew as a whole; of 362 `.odt` files all in both. Words put in and taken out in them change what they did before, to the file. All Markdown files at hand are left as they were.
- **Which part of its style a cell has** agrees with what Word wrote into 285 rows and 277 cells (`w:cnfStyle`), in all of them.
- **Beside LibreOffice 24.2.7.2:** five `.docx` and nine `.odt` files with many such tables, and a sample of our own with every kind of line, ground, height and place of words, written as `.docx` and `.odt`. The pages look the same.
- **300 random `.docx` files** are valid by the schema. Of 300 random `.odt` files 25 are not: 20 because of a heading's numbers that begin with 0 (000-APP-0376; the schema wants 1 or more), the others with findings of the kinds known before.
- **QEMU:** `write_walls_check` is new in the `edit` suite, and was not run yet: the processors were busy with a build for AArch64.
- **Built** for x86-64 and AArch64, 0 warnings: `write`.

**Not run** with this commit: anything in QEMU, `write_walls_check` too; the whole suites; the group "host tests"; AArch64 in QEMU; a real machine; Word.

**Known limits:**

- **What the parts of a table's style say of letters** (`w:tblStylePr` with `w:rPr`: a bold first row) is not shown.
- **Kept in the file and not shown:** lines across a cell, room between cells, words that run upwards, rows that may not be parted, waves and other ornaments of lines.
- **A row of an exact height** shows all of its words and is higher then. Word cuts them.
- **Tables that follow each other** have room between them on the pages of `write`; LibreOffice shows none.
- **How cells look is not recorded as a change,** and `write` says so while changes are recorded.
- **A cell without a ground** in an `.odt` table or row that has one is written with a white one.
- **A line beside a joined cell** that reaches beyond the cells selected stays as it is.
- **A table of more than 2 000 000 places** (rows by columns) has the usual lines.

## Related

[000-APP-0375](../issues/000-APP-0375-what-office-files-show-and-write-does-not.md) · [000-APP-0377](../issues-done/000-APP-0377-references-in-the-text.done) · [258-APP-0359](../issues-done/258-APP-0359-widths-of-table-columns.done) · [258-APP-0352](../issues-done/258-APP-0352-pictures-as-large-as-their-file-says.done)
