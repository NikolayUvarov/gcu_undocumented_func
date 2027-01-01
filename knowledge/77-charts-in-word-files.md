# Charts in Word files

Learned while `write` came to draw the charts of `.docx` files ([000-APP-0413](../issues-done/000-APP-0413-charts-of-word-files-on-the-pages.done), 2027-01-01). The format is that of ISO/IEC 29500-1, 21.2 (DrawingML, charts), the same as in workbooks ([49-spreadsheets.md](49-spreadsheets.md)). The files are 1986 `.docx` files, of which `write` reads 1971; they are test files and documents of the free office programs and libraries, so the counts say what such files have, not what people's documents have.

## Where a chart is

- The text has a drawing with `a:graphicData` of the kind `…/drawingml/2006/chart`, and in it nothing but `<c:chart r:id="…"/>`. It leads to `word/charts/chartN.xml`, and the size and the place are those of the drawing.
- **The numbers and names are in that part,** as the program that saved it last saw them (`c:numCache`, `c:strCache`), with the format of the numbers. So a chart can be drawn without the workbook that 109 of the 117 files have beside it (`c:externalData`).
- **Shapes drawn over a chart** (`c:userShapes`, 19 parts in 5 files) are a part of their own, with places in parts of the chart's width and height (`cdr:relSizeAnchor`). Their words stand in `cdr:txBody`, which is the `a:txBody` of slides and not the `w:txbxContent` of the text's own shapes.

## What such files have

117 files with 147 parts of charts.

| What | Files | Charts |
|---|---|---|
| bars, of them solid ones | 70; 14 | 76; 18 |
| pies, of them solid ones | 25; 7 | 27; 8 |
| lines | 16 | 17 |
| areas | 7 | 7 |
| rings | 4 | 18 |
| points at x and y | 4 | 5 |
| bubbles; webs; prices of stocks; a pie beside a pie; surfaces | 1 each | 1 each |
| several kinds in one chart | 7 | |
| what is said of numbers (`c:dLbls`) | 110 | 139 |
| what is said of one number alone, with words or a place of its own | 19 | |
| numbers or slices that look otherwise (`c:dPt`) | 29 | 46 |
| a legend | 80 | 93 |
| a title without words: 43 files; with words: 27 | | |
| places that the file gives (`c:manualLayout`) | 23 | |
| series without a look of their own | 30 | |
| a table of the numbers under it (`c:dTable`) | 7 | 9 |
| days in place of names (`c:dateAx`) | 6 | 6 |
| ends of an axis that the file gives; steps | 5; 2 | |
| names in groups (`c:multiLvlStrRef`) | 3 | 3 |
| a scale of powers; a trend line | 1; 1 | 1; 1 |
| no theme in the file | 7 | |

**What `write` draws of them:** all, and five of them but for a part: a trend line (0013), pictures as grounds (0020, 0050), a pie beside a pie (0065) and a surface (1194).

## What is easily read wrong

| What the file has | What it means |
|---|---|
| a series without `c:spPr` | It has a colour of the chart's style: `c:style` 2 (92 files) takes the six accents of the theme one after the other. 0002 (37) has one accent from dark to light, 0049 (1) has greys |
| `mc:AlternateContent` with `c14:style` | The same style and a hundred: `102` is `2`. 95 files have it beside `c:style` |
| `c:title` without words | The name of the series, where there is only one and it has a name; else the words "Chart Title", which LibreOffice shows too |
| no `c:title`, `c:autoTitleDeleted val="0"` | A chart with one series has its name as the title |
| `c:roundedCorners` missing | Square corners in LibreOffice, and so here, though the schema's default for the element's `val` is yes. 13 files, 11 of them by Word 2007 (`AppVersion` 12) |
| `c:crossBetween` of the axis of numbers | Says for the other axis whether its names stand between the ticks or at them |
| `c:overlap` and `c:gapWidth` | Parts of a bar's width, not of the place |
| a place of a legend with `x` and `y` alone | Where it begins; it is as large as it needs |
| `c:x` and `c:y` of a number's words | How far they are moved from their usual place, in parts of the chart, and not where they are |
| `c:wMode val="edge"` | `c:w` is where the right side is, and not how wide it is |
| `lumMod val="15%"` | The strict way to write `15000` (0948). Read as thousandths the colour is black |
| a date before 1 March 1900 | The day numbers of workbooks have a 29 February 1900 (ISO/IEC 29500-1, 18.17.4.1), which there was not |
| `0.##` with 5 | `5.`, with the point, as a format says it |
| `%` within quotes in a format | Is words: the number is not one of hundredths |
| a scale of powers without a number above nothing | There is no least power: a search for it did not end, until random files met it. Nor do sums of numbers of 1e308 have an end |

## Against LibreOffice 24.2.7.2

The pages with charts of all 117 files were made into PDFs by both and laid side by side. They agree in the kinds, colours, stacks, scales, words and places, but for what is here:

| What | The file | LibreOffice | `write` |
|---|---|---|---|
| solid kinds: bars, cylinders, cones, pies (0001, 0002, 0049) | `c:bar3DChart`, `c:view3D`, `c:shape` | drawn solid | drawn flat |
| a title that is to stand over the chart (`c:overlay val="1"`), with solid bars (0002, 0049) | no room for it | the solid body leaves some above it | it stands on the bars |
| words of bubbles with `c:showVal` (0013) | the value, which is y; the size would be `c:showBubbleSize` | the size | the value |
| steps of an axis that says none | left to the program | often more of them | fewer, as the words have room |
| names in groups (0056, 0346) | `c:multiLvlStrRef` | each level in a line of its own, a group's name in its middle, with lines between | each group's name stands under its first |
| bars between the first and the last line (0021) | `c:upDownBars` | not drawn | drawn |
| prices of stocks with what was sold (0061) | lines with `c:hiLowLines` and `c:upDownBars` at a second axis | only the last of the lines | all four |
| solid bars at a scale of powers (0004) | `c:logBase` | no bars | bars |
| words with places of their own (0040) | | | some of them still stand on others |

**Not tried:** Word and Excel themselves, so how they choose the ends and the steps of an axis is not verified here. `write` begins an axis at 0 unless the numbers lie closer together than a sixth of the largest one, and leaves a twentieth free above; that this is Excel's way is from memory. Charts since Office 2016 (`chartEx`) are in none of the files.
