# Spreadsheets: what OpenFormula settles, what it leaves open, and how a book is computed

What [259-APP-0288](../issues-done/259-APP-0288-the-core-of-a-spreadsheet.done) learned while writing the core of `calc`. Figures were measured on 2026-12-24 with the code of that task.

## The standard

- **Source:** [OpenDocument 1.3, part 4: Recalculated Formula (OpenFormula) Format](https://docs.oasis-open.org/office/OpenDocument/v1.3/os/part4-formula/OpenDocument-v1.3-os-part4-formula.html), OASIS Standard; the file read has SHA-256 `66c0252e7fc9851c8e0dcbc3651cba344db51a927e0b9de2d27bdea9bbd62559`. Facts are taken from it, no text.
- **It has no test cases.** Each function has a definition, some an example.
- **Seven functions people use are not in it:** `CONCAT`, `IFS`, `MAXIFS`, `MINIFS`, `SWITCH`, `TEXTJOIN`, `XLOOKUP`. A file must name them in some other way; how LibreOffice does was not checked yet.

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
- Not measured on MIND Core itself yet.

## A DEFLATE writer

`mind::deflate` ([259-APP-0290](../issues-done/259-APP-0290-deflate-and-zip-written.done)) against zlib 1.2.11 at its level 6, bytes:

| Input | `mind::deflate` | zlib |
|---|---|---|
| 300 000 times one byte | 363 | 307 |
| 200 000 letters, seven kinds by chance | 81 624 | 80 628 |
| 12 000 cells of a table in XML | 64 783 | 64 993 |
| bytes as often as Fibonacci's numbers | 29 774 | 29 384 |
