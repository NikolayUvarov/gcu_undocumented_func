# 259 — A spreadsheet: simple, but complete

**Type:** main task, tools · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** track G (user services) · **Constitution:** MC-4.1, MC-5.1, MC-11.3, MC-11.5, MC-11.11, MC-12.1, MC-12.3

**Recorded by:** the tools track, 2026-10-23, at the maintainer's request: spreadsheets, "simple but fully functional".

## Problem

- **No program on MIND Core keeps a table of numbers and formulas.**
- **"Simple but fully functional"** means what a user expects of any spreadsheet:
  - cells with values and formulas that recompute;
  - sheets, sorting and filtering;
  - formats, charts;
  - files that other programs open.
- It does not mean macros in a programming language, pivot tables at first, or collaboration.

## Plan

**The program `calc`** (its name is the maintainer's to change), in the console and in a `wm` window on `mind::tui`; charts in a pixel window.

**1. The sheet and its formulas.**

- **The grid:**
  - columns A…XFD and 1 048 576 rows, as other spreadsheets;
  - stored sparse, so that an empty sheet costs nothing (MC-5.1).
- **Cell values:** numbers (IEEE 754 doubles, displayed rounded to their format), text, booleans, errors (`#DIV/0!`, `#REF!`, `#NAME?`, `#VALUE!`, `#N/A`, `#NUM!`, `#CIRC!`), dates and times as serial numbers with a format.
- **Formulas:**
  - `=` with references: `A1`, `$A$1`, ranges `A1:B10`, other sheets `Sheet2!A1`, named ranges;
  - arithmetic and comparison, `&` for text, percent.
- **Functions,** a stated set first, each host-tested against its definition in OpenFormula (ODF part 4, ISO/IEC 26300):
  - **mathematical:** `SUM` `SUMIF` `SUMIFS` `PRODUCT` `ROUND` `ROUNDUP` `ROUNDDOWN` `INT` `MOD` `ABS` `POWER` `SQRT` `MIN` `MAX` `AVERAGE` `AVERAGEIF` `MEDIAN` `COUNT` `COUNTA` `COUNTIF` `COUNTIFS` `STDEV` `VAR`;
  - **logical:** `IF` `IFS` `AND` `OR` `NOT` `IFERROR` `ISBLANK` `ISNUMBER` `ISTEXT`;
  - **text:** `CONCAT` `TEXTJOIN` `LEFT` `RIGHT` `MID` `LEN` `UPPER` `LOWER` `TRIM` `SUBSTITUTE` `FIND` `SEARCH` `TEXT` `VALUE`;
  - **lookup:** `VLOOKUP` `HLOOKUP` `INDEX` `MATCH` `XLOOKUP` `CHOOSE`;
  - **date and time:** `DATE` `TODAY` `NOW` `YEAR` `MONTH` `DAY` `WEEKDAY` `EDATE` `EOMONTH` `DATEDIF`;
  - **financial:** `PMT` `FV` `PV` `NPV` `IRR`.
- **Recalculation:**
  - a dependency graph recomputes only what a change reaches;
  - a cycle is reported as `#CIRC!` on its cells, never as a hang;
  - `TODAY`/`NOW` are recomputed on F9 and at open.

**2. Editing.**

- **Movement:** by arrows, PgUp/PgDn, Ctrl+arrows to a block's edge, Ctrl+Home, `F5`/go to a cell.
- **Editing a cell:** in place or in the formula line (F2); Enter and Tab move on.
- **Selection:** ranges and whole rows and columns with Shift and the mouse.
- **Copy, cut and paste:**
  - with references adjusted, relative or absolute;
  - paste values only, paste formats only.
- **Fill** down and right (Ctrl+D, Ctrl+R) and a series (1, 2, 3…; dates by day, month).
- **Rows and columns:** insert, delete, hide; column width and row height; freeze panes.
- **Sorting** by one or more columns, ascending and descending, with a header row. **Filtering** by values and conditions.
- **Find and replace,** in values or formulas.
- **Sheets:** several per file, added, renamed, moved, deleted.
- **Undo and redo** for every change, with a stated depth.

**3. Formats.**

- **Number formats:** general, fixed decimals, thousands separators, percent, currency, scientific, dates and times, text, and custom format strings of a stated grammar.
- **Cell styles:** bold, italic, alignment, a colour and a background where the screen has colours, borders drawn with box characters.
- **Conditional formatting:** a colour by a value's rule.
- **Locale:** the decimal separator and the argument separator (`,` or `;`) follow the user's choice, as in other spreadsheets; files store the neutral form.

**4. Files.**

- **Its own file:** OpenDocument Spreadsheet (`.ods`, ISO/IEC 26300), the native format, so that LibreOffice opens it as it is.
- **CSV and TSV:** import and export, with the separator, the quote and the encoding (UTF-8) chosen.
- **Office Open XML (`.xlsx`):** import and export after `.ods`.
- **Converters run in a parser session** (MC-11.11). What a file has and `calc` does not (macros, pivot tables, unknown functions) is kept where it can be or listed to the user, never dropped silently (MC-11.5).
- **The file's version** is carried and checked (MC-4.1).

**5. Charts.** Bar, line, pie and scatter charts of a range, drawn in a pixel window; in the console as text bars. Kept in the file.

**6. For scripts.** `calc --eval <file> <cell>` prints a cell's value; `calc --to csv <file>` converts; `msh` scripts can read a sheet.

## Progress

- **2026-12-24, [259-APP-0288](../issues-done/259-APP-0288-the-core-of-a-spreadsheet.done):** the core, a library with host tests: values, dates, formats, formulas, 137 functions, what is computed again, circles, copies, rows and columns put in and taken out.
- **2026-12-24, [259-APP-0289](../issues-done/259-APP-0289-the-screen-of-a-spreadsheet.done):** the screen, in the console and in a `wm` window: typing and pointing at cells, selecting, copies, cuts, fills and series, rows and columns, sheets, names, formats, find and replace, undo and redo. Two things differ from the plan above:
  - `TODAY` and `NOW` are computed again by Shift+F9, as F9 is the menu in every program here;
  - rows have no height of their own: on a screen of characters each is one line.
- **2026-12-24, [259-APP-0290](../issues-done/259-APP-0290-deflate-and-zip-written.done):** DEFLATE and a ZIP archive written (`mind::deflate`), which `.ods` needs.
- **2026-12-24, [259-APP-0291](../issues-done/259-APP-0291-calc-opens-and-saves-files.done):** `.ods` and CSV read and written, F3, F4 and Shift+F4, a file on the command line and from `fm`; what a file has and the book has not is told, and asked about before it is lost. Files are read in `calc` itself, not yet in a parser session (MC-11.11).
- **2026-12-24, [259-APP-0292](../issues-done/259-APP-0292-sorting-and-filters.done):** rows sorted by up to three columns, and filtered by ticked values or two conditions a column, kept in the `.ods` file as LibreOffice reads it; `SUBTOTAL` of the rows shown.
- **2026-12-24, [259-APP-0293](../issues-done/259-APP-0293-how-cells-look.done):** bold, italic, places and colours of cells; fonts, borders and more of a file kept, though not shown. Borders at a cell's left and right are drawn; those above and below are since 259-APP-0306.
- **2026-12-24, [259-APP-0294](../issues-done/259-APP-0294-looks-of-whole-rows-and-columns.done):** looks and formats of whole rows and columns, to the sheet's end, kept in the `.ods` file.
- **2026-12-24, [259-APP-0295](../issues-done/259-APP-0295-circles-and-wide-tables.done):** some circles had `calc` compute for ever; mended, and compared with every path from each cell to each. A change in a wide table of different formulas is computed again up to 300 times faster.
- **2026-12-24, [259-APP-0296](../issues-done/259-APP-0296-formats-by-conditions.done):** formats by conditions: looks by a value, a text, a day or a formula, colours, bars and signs by a number, kept in the `.ods` file as LibreOffice has them.
- **2026-12-24, [259-APP-0297](../issues-done/259-APP-0297-excel-workbooks.done):** `.xlsx` read and written, compared with LibreOffice on 142 workbooks, 140 of them of other people. Not opened in Excel itself yet.
- **2026-12-24, [259-APP-0298](../issues-done/259-APP-0298-calc-for-scripts.done):** `calc FILE --line …` for scripts: values, a sheet as CSV, a book as another kind of file. `TODAY()` had been 30 years late since 0288 and is right now.
- **2026-12-24, [259-APP-0299](../issues-done/259-APP-0299-large-sheets-in-the-system.done):** a sheet of 100 000 rows and 200 000 formulas had ended the program in the system, where small objects have 12 MiB in all. The cells of a column lie in large parts now: it opens in 6 to 8 s in QEMU and is computed again in under a second, and a million numbers open.
- **2026-12-24, [259-APP-0300](../issues-done/259-APP-0300-charts.done):** charts of columns, bars, lines, a pie and points, each in a window of its own in `wm`, as lines of text in the console, kept in the `.ods` file as LibreOffice has them.
- **2026-12-24, [259-APP-0301](../issues-done/259-APP-0301-charts-in-workbooks.done):** charts read from and written into `.xlsx`, tried on 433 charts out of Excel's own files. Not opened in Excel itself. The whole suites `edit` and `wm` pass with it.
- **2026-12-24, [259-APP-0303](../issues-done/259-APP-0303-how-a-text-is-read.done):** what parts a text's cells, its encoding, its decimal sign and the order of its dates said by hand, in a dialog that shows the first rows so, or by a script.
- **2026-12-25, many different texts:** 400 000 of them had ended the program. Since a program's small objects may use its whole quota (000-KRN-0444, `main` e586c2da8), a CSV of 500 000 rows with a million different texts opens in 11 s in QEMU (x86-64, TCG, 4 CPUs, 512 MiB). `calc_large_check` in the `edit` suite opens 400 000.
- **2026-12-24, [000-APP-0304](../issues-done/000-APP-0304-dialog-buttons-take-a-press.done):** the dialogs are answered by a press on their buttons, of the mouse or a finger.
- **2026-12-25, [259-APP-0306](../issues-done/259-APP-0306-lines-around-cells.done):** lines around cells set by hand, and drawn on all four sides: those above and below in the blanks of the row over them.
- **Next:** nothing of the plan above can be done before what it waits for.
- **Waits:** files read in a worker that holds only their bytes (MC-11.11): asked of `KRN` in [requests-KRN.md](requests-KRN.md).

## Acceptance criteria

- **Host tests:**
  - every function against OpenFormula's examples;
  - recalculation and cycles;
  - reference adjustment on copy, insert and delete;
  - formats;
  - the `.ods` and CSV round trips;
  - a stated corpus of `.ods` and `.xlsx` files opened, with what was kept.
- **QEMU suites:** a sheet made, filled, sorted, filtered and saved as `.ods`, reopened, exported to CSV; a 100 000-row sheet opened and recalculated within a stated time and memory.
- **Docs:** `docs/tools/README.md` and `README_RU.md`.

## Related

[258](258-wysiwyg-document-editor.md) (a table or a sheet in a document), [257](../issues-done/257-full-text-editor.done) (CSV in the text editor).
