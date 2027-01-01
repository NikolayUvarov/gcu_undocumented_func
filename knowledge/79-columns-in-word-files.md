# Columns of text in Word files

Learned while `write` came to show them ([000-APP-0418](../issues-done/000-APP-0418-columns-of-word-files-on-the-pages.done), 2027-01-01). The files are 1986 `.docx` files of other programs' tests and of public repositories, named here by their numbers in the working set; they are not in this repository. What the elements mean is in ECMA-376-1, 17.6.3, 17.6.4 and 17.6.22. Word itself was not at hand: what it does is read from what it wrote into the files it saved.

## Word's own pages, read from a file

- **`docProps/app.xml` has `<Pages>`,** the number of pages that Word had when it saved the file. 141 of the 170 files with two sections or more were saved by Word or Outlook and say it.
- **`w:lastRenderedPageBreak`** stands in the run with which a page began. It stands as well where a **column** began: `0842.docx` has one page and one such mark, at the first words of its second column; `1526.docx` one page and six marks.
- Both are from the last time Word laid the text out, and programs that change a file later leave them as they are.

## What Word does

| What | Seen in |
|---|---|
| Columns before a section that goes on below (`continuous`) are made as high as one another | 0838, 0503, 1526: the marks stand at the middle of the section |
| A section of the type `nextColumn` with as many columns as the one before it goes on in the next column of the same page | 0842, 1273, 1275: one page by Word's count. LibreOffice 24.2.7.2 makes two |
| The same with another number of columns begins a page | 1272 (four, then two): two pages |
| An empty paragraph that only carries a section's end takes no room | 0503, 0938, 1273, 1275, 1287: with it the number of pages is Word's, and was one more before |

The last row is a conclusion from page counts. LibreOffice leaves such a paragraph out when it opens the file.

## What the files have

- **62 files have a section of two columns or more:** 76 sections of two, 21 of three, 5 of four, one of five.
- **17 have columns of unequal widths,** 7 a line between them, 20 a break of a column among their words.
- **In 39 the last section has columns,** which are filled one after another.
- **6 files have a section of the type `nextColumn`.**

## How near one comes

Pages of the 141 files with a count by Word, each laid out with the fonts that `write` has and LibreOffice finds on this machine:

| | As many pages as Word | Pages too many or too few, in all |
|---|---|---|
| `write` with columns, each section's empty last paragraph as a line, `nextColumn` as `continuous` | 107 | 80 |
| `write` with the rules above | 113 | 72 |
| LibreOffice 24.2.7.2 | 116 | 80 |

Most of what is left has nothing to do with columns: one file (0065, a book of 81 pages) makes 7 of `write`'s 72 and 20 of LibreOffice's 80.

## What did not work

- **Columns as high as one another by one division** (the height of all lines by the number of columns) leave a line over where a line has no room. `write` begins with that height and goes on to the next one at which something more has room, until all does.
