# Spreadsheets: what OpenFormula settles, what it leaves open, and how a book is computed

What [259-APP-0288](../issues-done/259-APP-0288-the-core-of-a-spreadsheet.done) learned while writing the core of `calc`, [259-APP-0291](../issues-done/259-APP-0291-calc-opens-and-saves-files.done) while giving it files, [259-APP-0292](../issues-done/259-APP-0292-sorting-and-filters.done) with filters, [259-APP-0297](../issues-done/259-APP-0297-excel-workbooks.done) with Excel's workbooks, and [259-APP-0300](../issues-done/259-APP-0300-charts.done) and [259-APP-0301](../issues-done/259-APP-0301-charts-in-workbooks.done) with charts. Figures were measured on 2026-12-24 with the code of those tasks.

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
| `CEILING(5;-2)` | an error: the number and the step must have one sign. `CEILING(-5;2)` is one too by the text; `calc` and Excel give -4 |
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

**These numbers are of a host and did not hold in the system.** A program's heap there gave small objects (up to 256 KiB) 12 MiB in all until 000-KRN-0444, in sizes of powers of two (`libmind/src/heap.rs`), and a `BTreeMap` node of 592 bytes takes 1024. A workbook of 100 000 rows and 400 000 cells, 35 MiB on the host, ended `calc` with `memory allocation of 592 bytes failed` in QEMU (x86-64, 512 MiB, a quota of 320 MiB; 2026-12-24, 259-APP-0298). By the heap's sizes, counted on acc-1, 160 000 cells take 14.9 MiB with numbers and 19.8 MiB with short texts, so about 120 000 and 95 000 of them fit. A program that keeps very many small objects has to be tried in the system.

**Since 000-KRN-0444** (`main` e586c2da8, 2026-12-25) small objects may use a program's whole quota. Measured with `calc FILE --line A100000 =COUNTA(A:D)` in QEMU (x86-64, TCG, 4 CPUs, 512 MiB, a quota of 320 MiB), from the command to its end: a CSV with a million numbers in 250 000 rows 9.2 s; in rows of two different short texts 400 000 texts 5.8 s, 600 000 7.4 s, a million 11.1 s. The bound is the 1 000 000 cells that `calc` takes, not the heap.

**Cells in large parts** (259-APP-0299): the cells of a column lie in vectors of up to 8192, 320 KiB each, which the heap takes from the kernel as blocks of their own; the row numbers lie beside them. Against a `BTreeMap` by row on the same book, in small objects by the heap's sizes: a million numbers 3.9 MiB in place of 93, a million texts 34 MiB in place of 124. Times on the host (this container, one run each, 300 000 rows):

| | `BTreeMap` | Parts |
|---|---|---|
| 900 000 cells laid | 156 ms | 50 ms |
| A column of 300 000 cleared, copied back | 46 + 78 ms | 36 + 36 ms |
| 200 000 in its middle cleared, copied back | 33 + 52 ms | 49 + 31 ms |
| 30 single rows put in or taken out | 2904 ms | 116 ms |
| 100 000 cells at random places | 32 ms | 268 ms |
| 300 000 cells of three columns read 20 times | 1279 ms | 726 ms |

Where a new part begins decides the time. A gap filled from its top took 367 ms while the rows went into the front of the part below; with a part of its own for them it takes 31.

100 000 rows of 5 cells on acc-1: the `.ods` written in 0.92 s and read in 1.29 s; as CSV written in 58 ms and read in 0.20 s (before the reading in parts).

**CSV has no standard way to say what it is.** What `calc` goes by:

- The separator is the one with which the most rows have as many cells as the first. Where two do as well, the comma comes last: in `1,5;2,5` it is in the numbers.
- A picture of a few kilobytes can pass for UTF-16 when the encoding is guessed. A text has no control characters but line ends, tabs, a form feed and `1A`; anything else is refused before it is taken for a table.
- `007`, `+7 999 …` and numbers of more than 15 digits are codes, not amounts: read as numbers they come back changed.
- `3/4/2026` says nothing of its order; only a number over 12 does. A file of one country read by the rule of another gets wrong days without an error, and the days over the 12th stay texts, which is how to see it. `calc` lets the order be said (259-APP-0303).
- Where the comma is both the separator and the decimal sign, the numbers are in quotes (`"1,5","2,25"`). With the comma as the separator `calc` takes no comma for a decimal sign by itself; it has to be said.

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
  - So `fo:border="none"` says something where the usual cell has a line at one side only. `calc` dropped it there until 259-APP-0306, and the cell got the line.
  - **A line between two cells is said by both,** or by one of them. Programs differ in what they show if the two say different lines; `calc` shows the stronger one (double, thick, thin, broken), and takes the other away when a line is set by hand.
  - Lines set by hand in `calc` (seven choices, all 15 sets of sides, with a usual cell that has lines and with one that has none) were read by LibreOffice and written again as `.ods` and as `.xlsx`: the lines of all 112 cells were the same in each of the eight files (259-APP-0306, 2026-12-24).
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

## Charts in an `.ods`

From nine charts LibreOffice 24.2.7 made over UNO ([tests/data/calc/charts.ods](../tests/data/calc/charts.ods)), from [OpenDocument 1.3, part 3](https://docs.oasis-open.org/office/OpenDocument/v1.3/os/part3-schema/OpenDocument-v1.3-os-part3-schema.html), and from 360 random charts of ours in 60 books, which LibreOffice opened and wrote again without a screen ([259-APP-0300](../issues-done/259-APP-0300-charts.done)).

**Where a chart stands:**

- A `draw:frame` with a `draw:object`, in the cell it is tied to or in the table's `table:shapes`. The object is a document of its own in the same archive, `Object 1/content.xml`, with `Object 1/styles.xml` or without.
- The manifest names the directory `Object 1/` with the type `application/vnd.oasis.opendocument.chart`, and its files.
- LibreOffice needs no picture of the chart beside it (`draw:image`), nor the numbers in the chart's own table: it draws a chart from its cells.

**What a chart says:** `chart:chart` has the kind (`chart:bar`, `line`, `area`, `circle`, `scatter`, …), each `chart:series` may have another. The names of places are the `chart:categories` of the axis x; the x of points are a `chart:domain`, in LibreOffice's files in the first series only, for all of them. Nearly all else is in styles of the family `chart`.

**What is easy to get wrong:**

| What | How it is |
|---|---|
| `chart:include-hidden-cells` missing | The hidden cells are in the chart (20.26, and LibreOffice). LibreOffice writes only `false`. Read the other way round, a chart lost its hidden rows and nothing told of it; the round trip through our own reader and writer passed, since both had the same mistake |
| Lying bars | `chart:vertical="true"` of the plot's style. The first place is lowest then, unless the axis has `chart:reverse-direction="true"` |
| A series named by a text, not by a cell | `loext:label-string`, no attribute of ODF, and the text stands in quotes as in a formula: `"&quot;North&quot;"`. Without the quotes LibreOffice drops the name |
| A wall and a legend without a style | LibreOffice draws the wall grey and the legend with a frame. A style with `draw:fill="none"` and `draw:stroke="none"` is needed for a plain one |
| A frame over the sheet without a graphic style | It has a border |

**Of the 360 charts** all came back with the same kinds, cells, names, titles, scales, colours, places and sizes. The random ones had found the first and the third line of the table: 117 and 71 charts were different before.

**Not tried:** other programs; how a chart looks in LibreOffice beyond nine of ours looked at in a PDF; charts with several areas in one series, which `calc` does not show.

## Excel's `.xlsx`

**Sources and samples:**

- ECMA-376, first edition, part 4 (`Office Open XML Part 4 - Markup Language Reference`) and its transitional schemas, from ecma-international.org. Facts are taken from it, no text.
- 145 workbooks from the tests of open packages, all under the MIT licence: readxl 1.6.0 (47), tidyxl 1.0.10 (42), xlsx2csv 0.8.8 (36), openxlsx 4.2.9 (17), openxlsx2 1.32 (3), and two of our own made with openpyxl. 103 of the 145 name an Excel as their maker, 10 a LibreOffice. They stay out of the repository.
- Five are refused, as they should be: four with a password and one `.xlsb`. Of each of the other 142 LibreOffice 24.2.7 made an `.ods`, which was read by `calc` and compared with what it makes of the `.xlsx`. **Excel itself was not at hand:** what is said of it here is from the standard, from files it wrote, or marked as believed.

**What a reader has to expect:**

- **Names in the package:** documents are found by `_rels/*.rels`, from the package's own to the sheets', not by usual names; the letters may differ from the archive's (`SharedStrings.xml`), a target may begin with `/`. All elements may have a prefix (`x:worksheet`).
- **Data after the archive's end.** One maker adds a few words of its own there. A strict reader of ZIP refuses such a file, LibreOffice opens it.
- **A cell may lack its place** (`r`): it is the next one, and so with rows.
- **`_x000D_` in a text** is the sign of that number, `_x005F_` an underscore before such a one; the same goes for formulas.
- **Two `workbookPr`** may be there, the second in an extension; only the first says from which year days are counted (`date1904`).
- **The first two fills of a file are "none" and "gray125" whatever stands there.** So it is believed of Excel, and `calc` does so. Four of the workbooks have solid black as the first, and LibreOffice shows their plain cells black on black.
- **A style's colour** may be a number of the theme with a tint. The theme's order is light 1, dark 1, light 2, dark 2, then the accents, not that of its document. `indexed` 64 and 65 are the screen's own two.
- **A style (`xf`) says all of itself.** One without `alignment`, or with a border that has no lines, has none, also where the usual style (the first) has them. In an `.ods` such a style has what its parent has. `calc` took it that way for both until 259-APP-0306. None of the 142 workbooks showed it: found by a file of our own.
- **Shared formulas** stand once; the others name its number, and their references go along.
- **A formula over the sheet's edge.** In a rule for the whole of column A the cell above is `A1048576`: a sheet goes on at its other side. `calc` reads such a reference as the nearer way, and writes it so.
- **Of a filter's rows** nothing says which were hidden by the filter and which by hand.
- **A workbook with a password** is an OLE file like the old `.xls`, with a stream named `EncryptedPackage`.

**Names of functions.** Those Excel has since 2010 have `_xlfn.` before them, two more `_xlfn._xlws.` (`FILTER`, `SORT`). Without it Excel shows `#NAME?` (believed). `CEILING` and `FLOOR` go by the sign of the step there, OpenFormula's by a third argument: ours are written as `_xlfn.CEILING.MATH` where the step is not a number above 0. `IF` with one argument, `ROUND` with one and `INDEX` with one are not allowed: the missing one is written.

**What LibreOffice needs to see in one,** each found by a file of ours it read otherwise:

- `cellStyleXfs` with the usual look, or it reads other letters for cells that look as usual.
- `s="0"` in an empty cell of a coloured row or column that is to look as usual, or the cell has the row's look.
- `operator` and `text` beside the formula in a rule about texts. It goes by `text` alone, so a text in a cell (`LEFT(B1,LEN($H$1))=$H$1`) is written as a formula's rule. In `SEARCH` of such a rule `*` and `?` stand for any signs: they get `~` before them.
- `stopIfTrue` where the rules are not to add up. In Excel all rules a cell meets give it what those before leave open; in LibreOffice the first gives the whole look. `calc` keeps for each rule which way is meant.

**Kept by one and not by the other.** LibreOffice ignores in a rule `stdDev`, the equal sign of an average, and `reverse` of a set of signs. From an `.ods` with a filter it made an `.xlsx`, without a screen, whose conditions have empty values (`val=""`). Rules' places in a column have an element in the schema (`alignment` of a `dxf`), which LibreOffice does not read, nor Excel (believed: its dialog has no such page); `calc` says so before it saves. A sheet's name has at most 31 characters and none of `[ ] : * ? / \`, a text at most 32 767: longer ones are cut, and told.

**What came out,** with 288 334 cells of the 142 workbooks:

| Different | How many | Why |
|---|---|---|
| Values | 8133, of them 7979 empty texts that LibreOffice drops | The others: pivot tables it computes again (68), formulas with other files' cells it makes errors of and `calc` keeps as values (81), 5 more |
| Letters and grounds | 139 | Gradients and patterns, mixed to one colour in another way (63); the first fill (36); pivot tables LibreOffice gives a look of its own (29); half a step in a tint (4); a colour of a theme the file has not (4); an empty cell without `s`, given its row's look (3) |
| Places in a column | 33 | Pivot tables (19); justified, spread and the like, which `calc` has not |
| Fonts, borders and more that is only kept | 14 827 | Nearly all in seven workbooks (14 375): the file has no `cellStyleXfs`, so LibreOffice takes a usual look of its own and names in each cell what differs from it (8571); a font without a word in it (`<font/>`), or none said (1690); bottom said for each cell where it is the usual (1176); a font named on one side only (2938). The others were not looked at one by one |
| Frozen lines, widths | 110 | LibreOffice writes no frozen lines where it runs without a screen (69); widths (41) |
| Rules' looks | 29 | A workbook made for it: `stdDev`, the equal sign of an average, `reverse` |
| Formulas | 12 | Capitals of a name |

- **Ours by the standard:** the 813 parts of the workbooks `calc` wrote from these, and the 800 of 160 random ones with rules, have no error by `sml.xsd` (but `xml:space`, which it has no place for and Excel writes itself). openpyxl and LibreOffice open them.
- **Random rules:** of 160 books of two sheets with one rule each, written by `calc` and read by LibreOffice, what is left different is LibreOffice's own: quotes in a text lost in its `.ods`, a bar whose least and greatest are both "the largest", a set of signs the other way round.
- **Time,** on the host: 500 000 cells written in 0.57 s and read in 0.52 s (`.ods`: 0.88 s and 2.08 s). A million coloured rows are written one by one, as the format has no way to say "to the end": 0.52 s and 2.5 MB, where an `.ods` takes a line.

## Charts in an `.xlsx`

From ECMA-376, part 4 (DrawingML, charts) and its transitional schemas; from the 433 charts `calc` read in 420 workbooks, 414 of them out of the tests of [Excel::Writer::XLSX 1.16](https://metacpan.org/dist/Excel-Writer-XLSX) (CPAN; they name Excel 12, that is 2007, as their maker) and the rest from packages named above; and from 360 random charts of ours, which LibreOffice 24.2.7 opened and wrote again ([259-APP-0301](../issues-done/259-APP-0301-charts-in-workbooks.done)). The workbooks stay out of the repository. **Excel itself was not at hand.**

**Where a chart stands:** the sheet's `drawing` names `xl/drawings/drawingN.xml`, and this in a `graphicFrame` names `xl/charts/chartN.xml`, each through the relations of its own part.

- A place is from cell to cell (`twoCellAnchor`), from a cell with a size (`oneCellAnchor`), or from the sheet's corner (`absoluteAnchor`). Lengths are in 914 400ths of an inch and whole: cut off instead of rounded, a chart moved a little with each saving.
- Between two cells the frame's own size is usually 0, so it is found from the widths and heights of what is between them. Hidden columns count for nothing in `calc`; LibreOffice made five of the 424 charts compared an inch or two wider, two of them beside a hidden column or set widths.
- What goes with a chart by its own relations: the styles Excel has written since 2013 (`chartStyle`, `chartColorStyle`), a theme of its own, and pictures and shapes in it.

**What is easy to get wrong:**

| What | How it is |
|---|---|
| The order of elements | The schema's, everywhere. Excel is believed to refuse a file with another; LibreOffice takes it |
| `plotVisOnly` missing | LibreOffice shows the hidden cells then if the file is of Excel 2007 (`AppVersion` 12), and leaves them out for one of version 16: tried with one workbook and that number alone exchanged. `calc` shows them, as nearly all files that say nothing are of the first kind |
| `roundedCorners` missing | Rounded by the schema's default, so a plain chart has to say 0 |
| Bars that lie | The first place is lowest, as in an `.ods`. With `maxMin` the axis of values goes to the top, and needs `crosses` `max` to stay below |
| Points | Each series has its own `xVal`: no x is taken from the first |
| The order of series | `order`, not their order in the file. LibreOffice exchanges the first two of a chart of prices (11 of 11) |
| Colours | None said: the accents of the theme in turn. A colour may be an accent with `lumMod`, `lumOff`, `tint` or `shade` |
| The numbers beside a formula (`numCache`) | Not needed: LibreOffice and openpyxl do without them, openpyxl writes none |
| A series named by a text | `<c:tx><c:v>`, the plain text. LibreOffice loses a name with a quotation mark in it when it writes its `.ods`: `With "quotes"` was gone, `Doubled ""quotes""` was there |

**What came out:**

| Compared | Result |
|---|---|
| 424 charts of the workbooks, against what `calc` reads in the `.ods` LibreOffice made of them | The same kinds, stacks, titles, scales, legends and colours. Different: the first two series of prices (11 charts), x said once or twice (1), "Chart Title" for a title without a text (1), widths (5), and what is only told: LibreOffice drops the links of titles to cells, the numbers and error bars at some lines, and the lines between series |
| Our own of each of them, made anew, by ECMA's schema | No error in 2647 parts. Of those kept as they were two errors, both in one file that has them from its maker |
| 360 random ones of ours, by the schema and through LibreOffice | No error in 780 parts. Different: names of a series with quotes in them (71), and the list of names asked for with one series (60), which `calc` neither shows nor writes |

**Not tried:** Excel itself; how a chart looks in another program beyond nine of ours in a PDF of LibreOffice's; charts since Excel 2016 (`chartEx`: waterfalls, trees, maps), which are told and not read.

## A DEFLATE writer

`mind::deflate` ([259-APP-0290](../issues-done/259-APP-0290-deflate-and-zip-written.done)) against zlib 1.2.11 at its level 6, bytes:

| Input | `mind::deflate` | zlib |
|---|---|---|
| 300 000 times one byte | 363 | 307 |
| 200 000 letters, seven kinds by chance | 81 624 | 80 628 |
| 12 000 cells of a table in XML | 64 783 | 64 993 |
| bytes as often as Fibonacci's numbers | 29 774 | 29 384 |

**The fixed code has 288 letters, not 286** (RFC 1951, 3.2.6). The last two are never used, but they are counted when the codes are given out: all the codes of nine bits, those of the bytes from 144 on, are after them. Our writer counted 286 until [259-APP-0327](../issues-done/259-APP-0327-short-texts-packed-wrong.done), so that a block in the fixed code was read back as other bytes, or not at all, when it had a letter of a language other than English. A block is in that code only when it is short, about 100 bytes of text, and a file's last block may be: of tables of 1 to 3999 rows with Russian words, 15 were written wrong (counted on the host, 2026-12-25). Tests in ASCII alone, or with much data alone, do not find it. A stream to compare with is zlib's own with `strategy=Z_FIXED`.
