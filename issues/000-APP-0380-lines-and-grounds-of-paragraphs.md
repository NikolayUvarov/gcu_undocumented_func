# 000-APP-0380 — Lines around paragraphs and the ground behind them, in `write`

**Type:** task, tools (`write/`) · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** in progress: written and tested on the host; its check in QEMU is to be run · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-11.5, MC-12.1, MC-12.3

## Problem

The part about paragraphs of the fourth point of [000-APP-0375](000-APP-0375-what-office-files-show-and-write-does-not.md); that about tables is [000-APP-0378](000-APP-0378-lines-and-grounds-of-tables.md). Of 1973 `.docx` files 49 have paragraphs that say lines of their own and 53 a ground, and in 30 a style in use says lines. `write` kept them in the file and showed none, and a warning set in a frame could not be made.

## Plan

1. **What a paragraph has:** four lines, each with a thickness, a kind, a colour and its distance from the words, and a ground: with the words and the code of a table's cells.
2. **On the pages, in a PDF, on the screen and in a web page.** Paragraphs one after another that look the same stand in one frame, which is closed at the end of a page and goes on on the next, as LibreOffice shows it.
3. **In the files:** words in braces in Markdown; `w:pBdr` and `w:shd` in `.docx`, `fo:border`, `fo:padding` and `fo:background-color` in `.odt`, of the paragraph and of its style. Only paragraphs that were changed are written anew.
4. **"Lines and ground" in the menu Paragraph,** for the paragraph at the cursor or those selected.

## Acceptance criteria

- [x] Host tests: what any lines and grounds of any paragraphs become in each kind of file and out of it again; steps back; frames that go over pages and stand in cells.
- [x] Real files: left as they are and written anew without a loss; a sample of frames of every kind beside LibreOffice's pages.
- [ ] In QEMU: a frame made by the dialog, seen on the page dot by dot, and what the files have.
- [x] The pages in `docs/write/` and `docs/tools/` say what is there and what is not.

## What is done

**For the user:** "Lines and ground" in the menu Paragraph. [docs/tools/README.md](../docs/tools/README.md), section 4.23.

**In the program:**

- `write/src/walls.rs`: what is around a paragraph is what a cell has, without the shade of a head, a place of the words and a height; room counts only at a side with a line. `write/src/walling.rs`: the dialog.
- `write/src/pages/around.rs`: the frames on a page, made of the lines of text that stand in them. `flow.rs`, `paging.rs`, `table.rs`: the room their lines take, and frames that are parted between two pages. `desk/`, `pdf/`, `hypertext.rs`, `web/`: where they are shown.
- `write/src/docx/looks.rs`, `docx/styles.rs`: `w:pBdr` and `w:shd` of a paragraph and of its styles, side by side. `write/src/odt/cells.rs`, `odt/styles.rs`: the same of `.odt` files, whose lines stand within the margins unless the settings say `InvertBorderSpacing`.
- `write/src/doc.rs`: a paragraph's note about code takes less room, so that a paragraph is not larger than before for its lines.
- `write/src/packed.rs`: its form is 20.

What the rules are is in [docs/write/format.md](../docs/write/format.md), [docx.md](../docs/write/docx.md), [odt.md](../docs/write/odt.md), [pages.md](../docs/write/pages.md) and [web.md](../docs/write/web.md). What real files have and what LibreOffice makes of them is in [knowledge/59](../knowledge/59-docx-files-changed-in-place.md) and [knowledge/58](../knowledge/58-opendocument-texts-changed-in-place.md), "Lines and grounds of paragraphs".

**Tested here** (2026-12-30, x86-64):

- **`tests/write_walls.rs`, `write_docx_walls.rs` and `write_odt_walls.rs`** (parts of the host tests of `write`): the words in Markdown, in items, headings and cells; the dialog and steps back; frames of neighbours, over pages and in cells; what a style and a paragraph say one over the other; a web page of ours. The random documents of all tests have paragraphs with any lines and grounds now.
- **All nine host tests of `write`** pass, 378 in all. Longer rounds of random documents: 4000 in Markdown, 4000 `.docx`, 2000 `.odt`, 4000 web pages and 1500 PDF files, without a failure. In `.odt` files with changes that are changed further seed 2273 fails: it is the document of 000-APP-0378's known seed. (That test took a caption's number for a loss where an earlier caption was taken out; it does not any more.)
- **Real files.** 1969 of 1971 `.docx` files stay as they were and 1966 are the same after they were written anew as a whole; of 362 `.odt` files all in both. Words put in and taken out in them change what they did before, to the file. All Markdown files at hand are left as they were.
- **Beside LibreOffice 24.2.7.2:** a sample with frames of every kind, as `.docx` and as `.odt`, looks the same on the pages of both, and so do the two files that `write` makes of it. Of twelve real `.docx` files nine have the same frames and grounds in both. In the others: text frames (`w:framePr`), whose place and width `write` does not know; a line between two alike; and a frame with room of 31 pt at some sides, which LibreOffice leaves out.
- **300 random `.docx` files** are valid by the schema. Of 300 random `.odt` files 25 are not, for the reasons told in 000-APP-0378.
- **Built** for x86-64 and AArch64, 0 warnings: `write`.

**Not run** with this commit: anything in QEMU, `write_frames_check` too, which is new in the `edit` suite: the processors were busy with a build for AArch64; the whole suites; the group "host tests"; a real machine; Word.

**Known limits:**

- **A kind chosen by hand** does not bring the lines that the style of that kind has in a `.docx` or `.odt` file; the paragraphs that have them in the file show them.
- **Kept in the file and not shown:** a line between two paragraphs in one frame (`w:between`), one at the outer edge (`w:bar`), shadows, frames that are not to be joined (`style:join-border="false"`).
- **Room in a `.docx` file** is of whole points, so 2 mm become 2.1.
- **Web pages of other programs:** the borders their style sheets give to paragraphs are not looked at.
- **Lines and grounds are not recorded as a change,** and `write` says so while changes are recorded.

## Related

[000-APP-0375](000-APP-0375-what-office-files-show-and-write-does-not.md) · [000-APP-0378](000-APP-0378-lines-and-grounds-of-tables.md)
