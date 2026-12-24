# Spreadsheets: what OpenFormula settles, what it leaves open, and how a book is computed

What [259-APP-0288](../issues-done/259-APP-0288-the-core-of-a-spreadsheet.done) learned while writing the core of `calc`, [259-APP-0291](../issues-done/259-APP-0291-calc-opens-and-saves-files.done) while giving it files, and [259-APP-0292](../issues-done/259-APP-0292-sorting-and-filters.done) with filters. Figures were measured on 2026-12-24 with the code of those tasks.

## The standard

- **Source:** [OpenDocument 1.3, part 4: Recalculated Formula (OpenFormula) Format](https://docs.oasis-open.org/office/OpenDocument/v1.3/os/part4-formula/OpenDocument-v1.3-os-part4-formula.html), OASIS Standard; the file read has SHA-256 `66c0252e7fc9851c8e0dcbc3651cba344db51a927e0b9de2d27bdea9bbd62559`. Facts are taken from it, no text.
- **It has no test cases.** Each function has a definition, some an example.
- **Seven functions people use are not in it:** `CONCAT`, `IFS`, `MAXIFS`, `MINIFS`, `SWITCH`, `TEXTJOIN`, `XLOOKUP`. LibreOffice writes them into a file as `COM.MICROSOFT.CONCAT` and so on, and `calc` does the same.

Where a reader may expect something else:

| What | In OpenFormula |
|---|---|
| `=-2^2` | 4: a sign before a number binds tighter than `^` (5.5) |
| `=2^3^2` | 64: `^` goes from left to right |
| `0^0` | 0, 1 or an error, as the program chooses. `calc`: `#NUM!` |
| `1="1"`, `1<"a"` | left to the program. `calc`: numbers, then texts, then logical values; never equal across kinds |
| `"5"+1` | left to the program. `calc` reads the text as a number or a date, else `#VALUE!` |
| `CEILING(5;-2)` | an error: the number and the step must have one sign |
| 1900 as a leap year | left to the program. With 30 December 1899 as day 0, the days from 1 March 1900 on agree with programs that take 1900 for one |

## Three things that are easy to get wrong

- **Rounding by powers of ten.** 2.675 is held as 2.67499999999999982236431605997495353221893310546875, so multiplying, rounding and dividing may give 2.67. People expect 2.68. `calc` rounds the 15 decimal digits a person sees.
- **Circles.** To mark a circle when a cell being computed is met again is not enough: which cells get `#CIRC!` then depends on where the computing began. The circle is the strongly connected part of the graph (Tarjan's algorithm, with a list of its own in place of recursion).
  - **With no list of its own for the cells in a circle** it is easy to get wrong. A cell that is done with keeps the number of the open cell it comes back to; that one may be closed into the circle later, and its number then means another cell or none. `calc` computed some books for ever by that (259-APP-0295). The tests written by hand and 4000 random changes had not shown it: circles need to be compared with every path from each cell to each.
  - **A cell in a circle has to follow all its references,** not only up to the first that leads back, or the circle depends on where the search begins.
- **Functions that stop early.** `SUM` may end at the first error, `AND` at the first `FALSE`. If the rest of the area is not asked for, a circle through the rest is found or not by chance. A function therefore needs its whole area first; `IF` and `IFERROR` need only the arguments they come to.

A test of 4000 random changes, compared every tenth change with a new book holding the same cells, failed on the last of these, and the second was seen while mending it; the tests written by hand had passed.

## What it costs

Intel Core i3-12100, Linux, one core, `rustc` nightly-2026-10-02 with optimisation:

| What | Time |
|---|---|
| 100 000 rows of 3 numbers and 3 formulas: computed from nothing | 133 ms |
| The same, a change in the first row (100 000 running sums after it) | 65 ms |
| The same, a change in the last row | 17 ms |
| A row put in at the middle | 50 ms, then all computed again: 128 ms |
| 2000 sums, each of one cell more than the last | 8 ms |
| 1500 formulas that each sum all 1500 | 175 ms to find the circle |

- **Memory:** 50 MiB for the 600 000 cells. A formula copied down a column is one tree, because its references are kept relative to its cell.
- **Stack:** a formula of 64 nested functions needed between 128 and 192 KiB on x86-64. AArch64 was not measured.
- **Formulas beside each other:** those one under another can be looked up as one, as a column is filled down. A row filled to the right, or a table with a formula of its own in each cell, has as many as cells, and comparing each changed cell with each formula takes the square of them: 1.9 s for 12 000 (259-APP-0295). In order by the part of the sheet they refer to (one column, 64 rows) it is 44 ms.
- Not measured on MIND Core itself yet.

## Files

Checked with LibreOffice 24.2.7 on Linux: files it wrote from a workbook of ours, and `calc`'s own opened in it, without a screen and over its UNO interface.

**What LibreOffice writes into an `.ods`** that a reader has to expect:

- A truth is a formula: `of:=TRUE()` with `office:value-type="boolean"`.
- An error is a text: `office:value-type="string" office:string-value="" calcext:value-type="error"`, with its name in the paragraph.
- Two spaces in a row stand in the paragraph as they are, though the standard makes one of them and has `text:s` for more. LibreOffice reads them back as two, so they must not be joined.
- The usual column is 0.889 in wide, 10 characters of `calc`.

**What LibreOffice needs to see in one:**

- The view of a sheet (the sheet shown, the cursor, rows and columns that stay) is taken from `settings.xml` only if the namespace `ooo` (`http://openoffice.org/2004/office`) is declared there. Without it the file opens with no complaint and all of that is lost.
- A conversion without a screen (`soffice --headless --convert-to`) writes no views and loses rows and columns that stay, so it is no test of them. Opening the file over UNO is.

**What costs memory.** A million cells are about 150 MiB of `content.xml`, packed into 8 MB. Held whole beside the book, they went over a limit of 128 MiB: `calc` wrote a file it then refused to read. It now reads the document a part of about 1 MiB at a time, cut after a row that is in no table of a cell or a shape, and goes through it twice, as a formula may name a sheet that comes later.

| A million cells (acc-1, Linux) | Memory |
|---|---|
| The book: numbers and formulas | 81 MiB |
| The book: texts, each another one | 126 MiB |
| More while an `.ods` is read | 2 to 5 MiB |
| More while an `.ods` is written | 6 to 22 MiB, the file among them |

100 000 rows of 5 cells there: the `.ods` written in 0.92 s and read in 1.29 s; as CSV written in 58 ms and read in 0.20 s (before the reading in parts).

**CSV has no standard way to say what it is.** What `calc` goes by:

- The separator is the one with which the most rows have as many cells as the first. Where two do as well, the comma comes last: in `1,5;2,5` it is in the numbers.
- A picture of a few kilobytes can pass for UTF-16 when the encoding is guessed. A text has no control characters but line ends, tabs, a form feed and `1A`; anything else is refused before it is taken for a table.
- `007`, `+7 999 …` and numbers of more than 15 digits are codes, not amounts: read as numbers they come back changed.

## Filters in an `.ods`

From [OpenDocument 1.3, part 3](https://docs.oasis-open.org/office/OpenDocument/v1.3/os/part3-schema/OpenDocument-v1.3-os-part3-schema.html), 9.5 and 19.688, and from LibreOffice 24.2.7 over UNO: files with 42 variants of a filter were opened, their conditions read back, and the filter applied anew. A sheet's filter is a `table:database-range` named `__Anonymous_Sheet_DB__0` (the sheet's number) with a `table:filter`; the rows it leaves out have `table:visibility="filter"`.

LibreOffice 24.2.7 does not follow the standard in five places. None of them gives a message, and the wrong rows show only when the filter is applied again:

| What | What it does | What `calc` writes |
|---|---|---|
| "Any of these" inside "all of these" (`filter-or` in `filter-and`) | Drops the inner part. The other way round it reads | The conditions multiplied out: `filter-or` of `filter-and` |
| `begins`, `ends`, `contains` with `!` before them | `begins`, `ends`, `!begins`, `!ends` and `!contains` are taken for "equal". Its own names are `begins-with`, `ends-with`, `does-not-begin-with`, `does-not-end-with`, `does-not-contain`; `contains` is the same in both | LibreOffice's names; both are read |
| `!empty` | Writes it, and reads it back as "equal to nothing" | `!=` with an empty value |
| `*` and `?` in the value of `=` | They stand for themselves in a filter, also when the document says wildcards are used | `match` with a regular expression |
| `match` | Is a property of the whole filter, taken from its last condition | Conditions with `match` last; then also texts with `.`, `(` and the like as expressions |

- The values of `filter-set-item` are texts as the user sees them: `1,5` where a comma is the decimal sign, `2026-12-24` for a day so formatted. A reader has to compare them with what the cells show.
- Not tried: other programs, and older or newer versions of LibreOffice.

## Looks of cells in an `.ods`

Found with LibreOffice 24.2.7 on Linux, by files it wrote from cells given their looks over UNO, and by comparing 18 properties of 108 places in its file and in ours made from it.

- **A cell's style is made from another by name,** and says only what differs: `ce2` from `Default`, `Default` from `style:default-style` of the family `table-cell`. The usual font stands only in the last, so a reader that stops at `Default` loses it.
- **A heading may take back what its parent has:** `fo:font-weight="normal"`, `fo:wrap-option="no-wrap"`, `style:use-window-font-color="true"` in place of a colour. These say something only where the parent says otherwise.
- **`fo:border` and `fo:border-left`:** LibreOffice writes the first when all four sides are alike, else all four, `none` among them. A child's `fo:border` is in place of a parent's single sides.
- **The place in a column takes two attributes:** `style:text-align-source="fix"` of the cell and `fo:text-align="start|center|end"` of the paragraph. With `value-type` the value's own place holds, whatever the second says (ODF 1.3 part 3, 20.364).
- **A font is named by `style:font-name`,** the name of a `style:font-face` in the same document; `content.xml` and `styles.xml` each have their own list. `fo:font-family` in the style itself, with no list, is read as well.
- **Whole rows and columns:** a coloured column is `table:default-cell-style-name` of its `table:table-column`; a coloured row is one cell repeated to the last column.
  - A cell that names no style in such a column has the column's; one that is to look as usual says `Default`.
  - The look of the last `table:table-column` goes on to the sheet's last column: a file that names six columns, the sixth coloured, has all after it coloured. So all 16 384 are to be named (259-APP-0294).
  - After the last row in use a coloured column needs rows repeated to 1 048 576, which LibreOffice writes itself.
- **Formats by conditions stand twice:** as `style:map` in the cell's style and as `calcext:conditional-formats` after the rows; see the next section.

**Colours of a file are for white paper.** Of LibreOffice's own cell styles `Heading 1` has black letters given as a colour, which on a dark screen means only "as usual". `calc` measures contrast with squares in place of the screen's curve; by WCAG's formula all 500 pairs of 25 grounds and 20 inks then have more than 2.5 to 1.

## Formats by conditions in an `.ods`

From files LibreOffice 24.2.7 wrote (one from a workbook with every kind Excel has, [tests/data/calc/rules.ods](../tests/data/calc/rules.ods)), and from what it makes of ours: 90 books of 40 sheets with random conditions each, 302 400 cells, exported as HTML and compared cell by cell; 3 books with random colour scales and bars, 10 080 cells, exported as PDF and measured in the picture ([259-APP-0296](../issues-done/259-APP-0296-formats-by-conditions.done)).

**What stands in the file:**

- ODF 1.3 (part 3, 16.3) has `style:map` in a cell's style, with a condition and the name of another style. It can compare and ask a formula, no more. LibreOffice writes it where it can, and all of its conditions once more in elements of its own, `calcext:conditional-formats` after a table's rows. Where both are there it goes by its own; ours alone are read by it whole.
- One `calcext:conditional-format` has a list of areas (`Rules.A1:Rules.A10 Rules.E1:Rules.E10`) and one condition or several, in their order. A formula in one is as the cell `calcext:base-cell-address` has it.
- The values: `>5`, `!=5`, `="x"`, `between(2,[.$D$1])`, `not-between(…)`, `formula-is(…)`, `begins-with("al")`, `ends-with`, `contains-text`, `not-contains-text`, `duplicate`, `unique`, `top-elements(3)`, `bottom-percent(20)`, `above-average`, `below-equal-average`, `is-error`, `is-no-error`. A day is an element of its own, `calcext:date-is`, with `calcext:date="last-7-days"` and the like.
- `calcext:apply-style-name` is the name the user sees (`ConditionalStyle_1`), while `style:map` has the encoded one (`ConditionalStyle_5f_1`).
- `calcext:show-value="false"` of an icon set stands in its first entry; of a bar, in the bar itself.

**A condition's style is applied with all that its parents say.** A style made from `Default` that only asks for a yellow ground also sets the letters to the colour `Default` names, if it names one, over the cell's own. The same goes for `style:data-style-name`: with `N0` in `Default`, a day under a condition was shown as `46368`. So `Default` must not name a format of numbers.

**Which cells a condition goes for:**

| | LibreOffice 24.2.7 | `calc` |
|---|---|---|
| A text and a number compared | Only "not equal" goes | The same |
| The first condition met | Gives the whole look, the others none of it | The same |
| A week | From Sunday; "the last 7 days" are today and six before it | The same |
| TRUE and FALSE | 1 and 0 | The same |
| "10 % of the largest" | So many cells, rounded down | The same |
| Empty cells in an average, among the largest, in "more than once" | 0, and alike | Not counted |
| "More than once" of texts | `Tea` and `tea` are two | One, as in `COUNTIF` |
| A reference that leaves the sheet | Goes on at its other side | `#REF!`, the condition does not go |
| An error in the condition's formula | Taken for 0 | The condition does not go |
| "Has not" where the text asked for is a number in another cell | Never goes | The number as a text |

**Colours by a number:** the mark reached first counts, `value <= mark`. A percent is one of the way from the first mark to the last where these are numbers or formulas, not from the least value to the greatest. With the last mark below the first there is no colour. The parts of a colour are cut off, not rounded.

**Bars:** with an axis at 0 (the usual) `min-length` and `max-length` do nothing: 0 stands at `-low / (high - low)` of the cell, and each side is measured by its own end. In the middle 0 stands at a half, both sides measured by the larger end. Without an axis a bar is `min + (max - min) · share` long, from the left.

**Of 302 400 cells** 199 were different in the first 30 books, 129 in the next 20 and 51 in the last 40, which had fewer of the known cases in them. For this run empty cells were counted as LibreOffice does. Those looked at, the most frequent in each run, are all in the table above. Of the scales and bars 75 cells were different: 74 in one book where the values, their least and their greatest were all 0, and one bar shorter than a point of the picture. Not compared: formats of numbers from a condition; other programs; Excel itself.

## A DEFLATE writer

`mind::deflate` ([259-APP-0290](../issues-done/259-APP-0290-deflate-and-zip-written.done)) against zlib 1.2.11 at its level 6, bytes:

| Input | `mind::deflate` | zlib |
|---|---|---|
| 300 000 times one byte | 363 | 307 |
| 200 000 letters, seven kinds by chance | 81 624 | 80 628 |
| 12 000 cells of a table in XML | 64 783 | 64 993 |
| bytes as often as Fibonacci's numbers | 29 774 | 29 384 |
