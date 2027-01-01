# DOCX files changed in place

What [258-APP-0342](../issues-done/258-APP-0342-word-texts-both-ways.done) learned while teaching the document editor `write` to read, change and save `.docx` files (`write/src/docx`). How it does so: [docs/write/docx.md](../docs/write/docx.md). What a reader needs of the format, and how lists are numbered: [46](46-docx-files.md). The same for `.odt` files: [58](58-opendocument-texts-changed-in-place.md). Measured on 2026-12-26 in a container on x86-64 with LibreOffice 24.2.7 and pandoc 3.1.3. Word was not at hand: nothing here is known of Word itself.

**Sources:** [ECMA-376](https://ecma-international.org/publications-and-standards/standards/ecma-376/), 5th edition, Part 1 and the transitional schemas of Part 4 (`wml.xsd`); the 1986 test documents of LibreOffice 24.2.7.2 named in [46](46-docx-files.md), which are not in the repository; the behaviour of the two programs. `tests/data/write/libreoffice.docx` is our own text, saved by LibreOffice.

## Files met

- **Of 1986 files 1971 are read.** The 15 others: four encrypted ones; five whose XML is damaged; three with names in the archive that lead out of it or stand twice; one that LibreOffice's project keeps scrambled; two that are ODT under another name.
- **What stands in 1972 of them beside words:** bookmarks (1097), tables (471), a part in two ways, `mc:AlternateContent` (288), marks of the spelling checker (263), fields (200), controls, `w:sdt` (143), ends of sections within a paragraph (130), tracked changes (71), frames by `w:framePr` (62), notes (58), cells joined downwards (35), comments (26), symbols (11), notes with a sign of their own (7), cells joined in the old way, `w:hMerge` (1). Six are of the strict form, 22 may hold programs.
- **1603 files have `w:rsid…` attributes** on paragraphs and runs: numbers of editing sessions. They part a word into several runs that look the same.

## Writing what others read

- **The order of elements is part of the format.** `w:pPr`, `w:rPr` and `w:tcPr` are sequences in the schema. LibreOffice reads any order (tried with both turned round), and so does pandoc. So only a check against the schema finds a mistake there. All of 1968 files written anew pass it but one, whose table inside of a run is its author's.
- **Names of XML spaces are declared on the root.** A paragraph written anew may need `wp:`, `a:`, `pic:` or `r:` in a part that did not have them. A part in which nothing is written anew must not get them, or it changes for nothing.
- **The main part says in `[Content_Types].xml` what it is:** a text, a template, a text with programs or a template with programs. If the programs are left out, the entry has to change too. It stays where it was in the list, else the part differs for no reason.
- **`w:hyperlink` with `w:anchor` needs a `w:bookmarkStart` and a `w:bookmarkEnd`** there, with a number (`w:id`) that no other has. They are two elements that may stand far from one another, so they have to be two things in the text, not one.
- **A note with a sign of its own** is `w:footnoteReference w:customMarkFollows="1"` and then the sign, **in the same run**. With the sign in the next run LibreOffice shows a number before it as well.
- **Notes need not stand in `word/footnotes.xml` in the order of their signs in the text.** In 3 of the 1986 files they do not (1387, 1389, 1395: signs 4, 5 and notes 5, 4), and nothing in ECMA-376-1, 17.11, asks for it. A program that goes through both at once has to look notes up by `w:id` (2027-01-01, [000-APP-0420](../issues-done/000-APP-0420-word-files-that-did-not-come-from-their-reader.done)).
- **A paragraph in an item without a number of its own** has the list's indent and no `w:numPr`. The same paragraph after a table inside of the item must not get a number either: the table stands beside the item in the file, not in it, for a list is only a property of paragraphs.
- **Two lists in one place are one list** if they have the same `w:numId`. A new list needs a new `w:num`, with `w:startOverride` if it shares its scheme.
- **What a paragraph is** follows from the style's name, not its identifier. A German file says `berschrift1` and `heading 1`. New styles therefore have the names of Word's own (`w:name`, 17.7.4.9).

## Sheets and sections

In 1973 files that could be read, and in LibreOffice 24.2.7's PDF files of them (2026-12-26, [258-APP-0354](../issues-done/258-APP-0354-the-documents-own-paper.done)):

- **1767 files have one section, 36 none, 170 more than one.** 68 have sheets of different sizes or margins, and in 64 of those the first is not the last. So neither end of the file tells what a document is on. The paper that most of its text is on, counted by letters, is what one would call its own; counted by paragraphs it was another one in 17 files.
- **Sizes:** A4 in 827, Letter in 677, A6 on its side in 133. **Margins:** 25.4 mm on all sides in 514, 25 mm in 410, 20 mm in 193. 11 sections have no `w:pgSz`, 16 no `w:pgMar`. **LibreOffice takes Letter and an inch then,** also where there is no section at all: so are its pages of 36 files that name no size.
- **6 sections have a gutter** (`w:gutter`), which is added to the left margin. **5 have a margin below nothing:** as wide as it says, but a high header does not move the text down from there (17.6.11).
- **A4 is 11906 × 16838 twentieths of a point,** and 11907, 11909 and 11900 were met for it.
- **`w:orient` is only what a printer is told.** The width and the height are those of the sheet as it is seen. `w:code`, a printer's number of the size, is wrong once the size is another one.
- **Checked:** the paper read is the size of LibreOffice's pages in 396 of 399 files, one for each paper and up to three; the other three have sheets of several sizes. Of 1971 files changed to 200 × 260 mm, 1969 have nothing that the schema refuses and did not refuse before; in the other two the order of a section's parts was wrong already. In 271 of 282 of these LibreOffice has such pages alone, in the other 11 those of the sections with another sheet too.

Parts of a document on papers of their own, in the same 1973 files and with LibreOffice 24.2.7.2 (2026-12-31, [000-APP-0384](../issues-done/000-APP-0384-sheets-of-two-sizes-in-write.done)):

- **How sections begin:** of those that follow another one 194 go on in the page (`continuous`), 136 begin a page (`nextPage`, or nothing said), 8 an odd page, 4 an even one, 8 a column.
- **100 files have sections that begin a page, and in 50 of them such pages have another sheet or other margins.** Between two parts on different papers (68 places) the new one begins with a paragraph 52 times, with a table 11 times. The part before ends in an empty paragraph 39 times, in an empty one after a table 10 times and in words 18 times.
- **How a section begins is said at its own end,** as all it says: `w:type` in the last paragraph of the part it is of.
- **Sections that go on in the page may say another sheet** (17 files). LibreOffice keeps the sheet of the first of them for the whole page and those after it. `write` takes the one that most of the text is on; they differ in one file (`0160.docx`: Letter here, A4 there).
- **A section's end may stand in what a field made,** such as an index in two columns or a list of contents (7 of the 170 files with several sections). A reader that keeps such a field as a whole has to look for ends in it, or it counts one section too few and gives all papers after it to the wrong text.
- **An empty paragraph with nothing but a section's end** after a page break is a page of its own by the text. LibreOffice leaves the paragraph out, so it has a page less in `0919`, `0938`, `1123`, `1181`, `1315`, `1372` and `1524.docx`. What Word does was not seen.
- **A sheet with next to no room for text** (`1063.docx`: 148.5 × 74.3 mm with margins of 25 mm) is not taken by `write`, which needs 25.4 mm; LibreOffice shows it.
- **Checked:** of the 50 files the pages have LibreOffice's sizes in its order in 47: in 42 to the point, in 5 with halves of a point rounded the other way. The others are `0160`, `1063` and `1686` (two sections at the end of the text, which no schema allows). The 95 files whose pages changed have as many pages as LibreOffice's in 80; before it was 20.

## Heads and feet of pages

In 1986 files, of which 1973 can be read, and in LibreOffice 24.2.7's PDF files of them (2026-12-30, [258-APP-0363](../issues-done/258-APP-0363-heads-and-feet-of-docx-files.done)):

- **443 files name parts for heads or feet.** 978 of these parts are empty and 633 have something in them: Word makes six for a file as soon as one is asked for. 294 files have words there, 174 the page's number.
- **Fields there:** `PAGE` 236, `NUMPAGES` 28, `STYLEREF` 11, a date 8. They are three `w:fldChar` with the words between them; 18 are `w:fldSimple`.
- **`w:titlePg` is on in 95 main sections, `w:evenAndOddHeaders` in 41 files.** A file may have parts for the first or for even pages and not say these: then they are not shown (17.10.6, 17.10.1).
- **A kind that a section does not name is that of the section before it** (17.10.5); in the first section it is empty. So with `w:titlePg` and no part for it the first page has an empty head, and not that of the other pages.
- **92 files with heads have several sections,** and 47 of them have others in another section than in the one with most of the text.
- **The section's end stands in its last paragraph** (`w:sectPr` in its `w:pPr`), before that paragraph's words. Code that counts a section's words up to the `w:sectPr` gives those of the last paragraph to the next section. In one file (0668) a
  text box stands in that paragraph, so the paragraph's end is not the next `</w:p>` either.
- **Numbers that begin elsewhere** (`w:pgNumType`, 17.6.12): `w:start="0"` in 34 sections, `1` in 59, others in about 7; Roman digits in 4, Hebrew ones in one.
- **About 45 parts have the number in a frame** (`w:framePr`, 17.3.1.11) at the right, in the middle or at a place of the margin: Word's own way to put a number into a corner. The paragraph after the frame stands beside it there.
- **`w:ptab`** (17.3.3.23) is in the feet of 16 files and in the head of one, mostly to the right of the margins: a tab that needs no stop and goes along when the paper is changed.
- **81 pictures** stand in heads and feet of these files, 45 in a line and 36 anchored to a place, some of them as large as the page.
- **`w:footer="0"`** (0747): LibreOffice puts the foot above the margin below the text, `write` at the paper's edge, as the number says. What Word does was not seen.
- **Beside LibreOffice,** the first three pages of 79 files with words in these places: of 537 words 346 stand within 6 points of its height and 375 within 12 of its side; 48 files are right as a whole. The others that were looked at have framed
  numbers, text boxes, tables that text flows around, rows of a fixed height (`w:trHeight`), or a head that runs down the whole side of the page behind the text (0152, numbers of lines). `write` does not show these so.
- **Checked:** 400 random documents with heads and feet are valid by the schema, their parts as well. One word more in the paragraphs of 1973 files, those of the heads and feet too, was kept without another change but for those that could not be saved before either.

## Comments

In the files and in LibreOffice 24.2.7 (2026-12-26, [258-APP-0346](../issues-done/258-APP-0346-comments-in-write.done)):

- **In the files:** 30 of the 1986 have a part with comments, 78 in all. 43 have a range and a sign, 21 the sign alone, 14 stand in the part and nowhere in the text. 24 have no date. One has a table in it, eight files have bold or slanted words in them.
- **The part has any name:** two files call it something else than `word/comments.xml`. Its relation tells.
- **Ranges** stand within one paragraph but for one, whose end stands between paragraphs. They overlap in three files. The sign (`w:commentReference`) follows the range's end in 40 of 43.
- **No file has a comment's mark in a note, a header or a footer.** ECMA-376-1 does not let a part of a header or a footer lead to comments (11.3.2, 11.3.6, 11.3.9). LibreOffice refuses to open a file with a `w:commentRangeStart` in a footnote at all. So a comment on a note's words goes to the note's sign in the text.
- **Answers and settled comments** are in `commentsExtended.xml` (7 files; one has an answer), which names a comment by the `w14:paraId` of its **last** paragraph. Two more parts, `commentsIds.xml` (5 files) and `commentsExtensible.xml` (1 file), go by the same number.
- **ECMA-376's schema** does not have `w14:paraId`. A part that uses it has to name `w14` in `mc:Ignorable`, as Word's do. Everything else in 200 random files of ours is valid by the schema.
- **LibreOffice reads** the answers and what is settled, but writes no `w15:paraIdParent`. It takes a comment on a place with answers right only if it has a range with nothing in it. A range from one cell of a table to another may take the comment along with it.
- **Checked:** 360 comments of 200 random documents were the same in LibreOffice from our `.odt` and our `.docx` files, by names, dates, words, answers and what is settled, but for the ranges between cells.

## Recorded changes

In the 1986 files and in LibreOffice 24.2.7 and Pandoc 3.1.3 (2026-12-26, [258-APP-0347](../issues-done/258-APP-0347-tracked-changes-in-write.done)):

- **In the files:** 80 have words or ends of paragraphs that were put in, taken out or moved. `w:ins` stands around runs 189 times in 41 files, `w:del` 225 times in 39; `w:moveFrom` and `w:moveTo` about 30 times in 13. 73 files ask for changes to be recorded (`w:trackRevisions`), most without having any.
- **Ends of paragraphs** are marked in the `w:rPr` of `w:pPr`, and more often than words: 336 taken out (27 files), 93 put in (18).
- **One within the other:** a `w:del` within a `w:ins`, in 4 files, says that words were put in and taken out again.
- **Rows** are told in `w:trPr`: 15 put in (6 files), 38 taken out (7). The words in them are marked besides, not always all of them. Cells of their own, `w:cellIns` and `w:cellDel`, are in 7 files.
- **Looks that were others before:** `w:rPrChange` in 14 files, `w:pPrChange` in 20. They hold the old looks.
- **An end that was taken out where the next paragraph stands elsewhere,** in another cell or after a table: `write` leaves it as long as anything is left in its paragraph, else that paragraph goes. In one file (`1323.docx`) LibreOffice joined such paragraphs otherwise.
- **The switch,** `w:trackRevisions`, has its place in the row of `CT_Settings`: after `w:revisionView`, before `w:doNotTrackMoves`. Turned in 1969 files (72 had it), all parts stay valid by the schema where the originals are, and nothing else of the text is another one (2026-12-26, [258-APP-0348](../issues-done/258-APP-0348-changes-recorded-while-editing.done)). LibreOffice has the switch as the file says in 100 of 100 documents of `write`.
- **A row whose words are all marked is not a marked row.** In LibreOffice an empty row stays of it, once words that were taken out are accepted or words that were put in are taken back, unless its `w:trPr` has the mark too; with the mark the row goes (three rows, both ways). `write` puts one there where all of a row is of one hand, and LibreOffice writes it back.
- **LibreOffice puts a zero-width joiner** (U+200D) into empty cells that were put in or taken out (`w:cellIns`, `w:cellDel`) when it saves such a file (`1423.docx`).
- **Checked:** the 80 files, written anew by `write`, are valid by the schema where the originals are. Read by LibreOffice they have the words of the originals with all accepted and with all taken back in 157 of 160 comparisons. The other three are a table of another width (`accept` of one file) and that joiner, which it did not put into ours (both ways of `1423.docx`). Pandoc reads them as the originals in 157 of 160; the others are a file whose field differs, as it did before this, and one with other empty lines.
- **A link whose field was partly taken out** (`1162.docx`): once that is accepted, what is left of the field is read as another link. `write` tells so before the save.

## How styles make a text look

From the 1986 files, of which 1949 could be asked (2026-12-27, [258-APP-0356](../issues-done/258-APP-0356-styles-of-office-files.done)):

- **The usual style is the text's in half of them.** The style marked `w:default="1"` has most words of the text in 1099 files; in 549 there is no plain text outside lists and tables. The others have styles named "Normal" that are not the usual one (92), "Body Text", "No Spacing", "Normal (Web)", "Standard" and their own.
- **One style has nearly all of the text:** all of it in the median file, 80 % in the tenth part with the most styles.
- **Fonts come from the theme** (`w:asciiTheme="minorHAnsi"`) in 760 files, then Times New Roman 183, Liberation Serif 106, Calibri 85, Arial 77. What the theme's names stand for is in `theme1.xml` alone.
- **Lines:** 1.15 (`w:line="276"`) in 463 files, nothing said in 333, 1.08 (`259`) in 325, `240` in 107.
- **What paragraphs say themselves beside it:** room or lines (`w:spacing`) for 30 % of the text, alignment (`w:jc`) for 23.5 %, indents (`w:ind`) for 12 %.
- **Below all styles** stand 10 points of Times New Roman in single lines, if `w:docDefaults` says nothing.
- **18 files mark no style as the usual one;** six of those have one named "Normal", which LibreOffice takes for it. Some have a text that names a style, `Title` for one, which is nowhere in the file: it is plain text, and becomes a title if somebody adds a style with that identifier.
- **Room around paragraphs says two things:** how far they stand apart, and for `write` whether a list is loose. So another room of the body's style closes lists up or opens them, though nobody touched them.
- **Checked:** other looks were written into the styles of 1969 files. All parts stay valid by the schema where the originals are, `document.xml` keeps every byte, and read again the styles say what was asked for; in 586 files a size that is not of half a point was rounded, which `write` tells.
- **Pages beside LibreOffice's:** for 430 files of the sample (`.docx` and `.odt`) `write` makes as many pages as LibreOffice for 330; before it read styles it was 316. Where they differ now, paragraphs and words have sizes and room of their own, which `write` does not show yet.

**Letters and sizes of words** (2026-12-27, [258-APP-0357](../issues-done/258-APP-0357-letters-and-sizes-of-words.done)), from 2266 `.docx` and `.odt` files with words in them:

- **487 have words with a font or a size that is not their kind's.** In 176 of these it is at least nine words of ten: programs say the look of each run again instead of changing a style.
- **Most words of a kind say the same.** With the kinds made to look as more than half of their words do, 238 files have words with looks of their own, and 20 have them on more than half of their words.
- **LibreOffice's table of fonts misleads:** in files saved by it `w:family` is `roman` for Calibri in 55 of 66 files and for Tahoma in 18 of 21, and 14 files have two entries for Arial, `swiss` and then `roman`. A few files by Word say `roman` of them too (10 each). A reader that believes it shows these letters with serifs, so the name of a common font has to come before what the table says.
- **A page break has a run of its own** with a font and a size, though nothing of them is seen but the height of an empty line.
- **Spaces do not make a line higher:** in a line with other words, spaces of 72 points between words of 11 leave the line as high as the words need (`1086.docx`, a sample about this, in LibreOffice 24.2.7). By its words that was found in Word; it was not tried there.
- **Checked:** stretches of words in 1969 `.docx` and 362 `.odt` files were given other letters and sizes. Read again, all say what was asked for, and the parts of the `.docx` files are valid by the schema where the originals are.
- **Pages beside LibreOffice's:** as many for 329 of the same 430 files. Three files came nearer (one from 10 pages to 20 of 23), five went farther: columns of tables have widths of their own there, rows go over the end of a page, and room that paragraphs say themselves was not taken then.

**Room, lines and indents of single paragraphs** (2026-12-27, [258-APP-0358](../issues-done/258-APP-0358-looks-of-single-paragraphs.done)), from 1972 `.docx` files:

- **In the text itself,** outside lists and tables, 1571 of 8239 paragraphs with words say room or lines (`w:spacing`) and 678 an indent (`w:ind`), in 248 and 109 files. In 178 files it is more than half of the paragraphs: programs say it again instead of changing a style, as they do with letters. In lists and tables 5173 and 1262 of 12 259 do.
- **An indent in letters comes first** (`w:leftChars`, `w:firstLineChars`, 17.3.1.12): 132 paragraphs have one. A program that changes `w:left` and leaves it there changes nothing in Word. So it is with `w:beforeLines` and `w:beforeAutospacing` beside `w:before`; 128 paragraphs in 28 files have room of the second sort.
- **A list's looseness is only the room around its paragraphs,** so a paragraph's own room and "this list is loose" are one thing in the file. A writer has to settle first how the list will be read again, and then say of each paragraph what is missing.
- **A paragraph may be a heading without the style of headings** (`w:outlineLvl` of its own, 17.3.1.20), and then that style's `w:pageBreakBefore` is not its. In `0450.docx` three styles are so: read as headings that begin a page each, they made 130 pages of the 46 LibreOffice has. So a paragraph needs a way to say that it begins none though its kind does.
- **The end of a column is that of a page where there is one column** (`<w:br w:type="column"/>`, 17.18.4): 2 of 22 files with such breaks have no columns; `0450.docx` starts 40 pages so.
- **`w:contextualSpacing` outside of lists** (no room between two paragraphs of one style, 17.3.1.9): see "Paragraphs of one style without room between them" below.
- **What a style of tables says of paragraphs and letters** in its cells counts too (17.7.6): in `0523.docx` the size of all words of a table comes from there. `write` does not look at it.
- **Checked:** other room, lines and indents were given to paragraphs of 1969 files, 5907 of 5913 changes without a loss; the other six are in two files with a damaged part, which are not saved. The parts are valid by the schema where the originals are.

**Widths of tables** (2026-12-27, [258-APP-0359](../issues-done/258-APP-0359-widths-of-table-columns.done)), from 1972 `.docx` files, 470 of them with 774 tables:

- **Four places say a width:** `w:tblW` (17.4.63), `w:tblGrid` (17.4.48), `w:tcW` of each cell (17.4.71) and the layout (17.4.52). `w:tblW` in twentieths of a point agrees with the grid's sum in 214 of 219 tables, `pct` in 64 of 67,
  and the cells' widths agree with the grid in 626 of 676. About 29 tables say no width at all.
- **A grid may be nothing but a count of columns.** Libraries write `w:gridCol` of 1000 or so for each column beside `100 %`: such an even grid says nothing where the cells say something else.
- **Beside the text's width** the grids of 686 tables that stand in no other are: as wide in 182, wider by up to 3 % in 141, by up to 10 % in 43, by more in 37, from half to 95 % in 122, narrower in 130. The 3 % are the room in the
  cells at both sides, twice 108 twentieths of a point: a table whose words begin where the text does stands out by 0.075 inch at each side.
- **Whether it does so is told by `compatibilityMode`** in the settings. The same table begins 0.075 inch farther out in LibreOffice 24.2.7 with 11 or 14 than with 15 (seen in the `.fodt` it makes). Of 1980 files 715 say 15, 837 say less, 428 say nothing. Then it is 12
  by [\[MS-DOCX\]](https://learn.microsoft.com/en-us/openspecs/office_standards/ms-docx/90138c4d-eb18-4edc-aa6c-dfb799cb1d0d), 2.3.5, so `write` lets the table stand out; LibreOffice takes such a file as one with 15. The files `write` makes say 15.
- **Where tables stand:** 44 in the middle, 6 at the right, 177 say an indent (`w:tblInd`), 185 have text around them (`w:tblpPr`), 86 stand in a cell.
- **Pages beside LibreOffice's:** with the widths taken, 339 of 430 real files have as many (338 before), and the mean of |log(ours/theirs)| over all is 0.247 (0.319 before): long files with tables came nearer.
- **Checked:** 832 tables in 470 files were given other widths and places. All say what was asked for when read again, and the parts are valid by the schema where the originals are. LibreOffice 24.2.7 shows the widths, the middle, the right and the indent
  of a sample as they were set. Not opened in Word.
- **Pages beside LibreOffice's:** as many for 338 of the same 430 files, from 329. Of 35 files with more than three pages 10 are within a tenth of its number, from 11, and the median is 0.83 of it, from 0.86; the mean distance (of the logarithms) is 0.319, from 0.331. Those looked at (`0212`, `0231`, `0523`, `1168`) differ by the widths of a table's columns, the heights of its cells and the two points above.

**Tab stops** (2026-12-27, [258-APP-0361](../issues-done/258-APP-0361-tab-stops.done)), from 1972 `.docx` files:

- **How many:** 3078 tabs in 123 files, 1006 paragraphs with some, and 688 of these have stops of their own (`w:tabs`, 17.3.1.38). Stops are in the paragraphs of 162 files and in the styles of 679, where most lead to nothing: headers and footers in the middle and at the right.
- **What kinds:** left 7408, `clear` 687, right 566, `decimal` 93, `num` (old lists) 72, `center` 30. What leads there: nothing 4250, a line 2052, dots 374. Mostly one or two in a paragraph; 492 have 13, one 31. No file has `w:ptab`.
- **How far without a stop** (`w:defaultTabStop`, 17.15.1.25): 720 in 1091 files, 708 in 521, 709 in 201, others in 78. 81 say nothing, which is 720, half an inch.
- **`w:tab` is two things.** In `w:tabs` it is a stop, in `w:r` a tab. Code that looks for words by the name takes a paragraph with stops for one that has words before its field. So it was in `write`: a list of figures (`0065.docx`) was no longer one thing.
- **In a list of contents each paragraph says a stop at the right with dots,** mostly beyond the paragraph's own right indent, and the words end there. A program that takes the indent for the end of the line puts the numbers of pages elsewhere.
- **LibreOffice 24.2.7 beside ours,** in 18 cases that are not plain, the same with `compatibilityMode` 14 and 15. A large tab makes a line of small letters no higher. A tab whose words find no room on the line goes to the next one with them. Words that are too long for a stop at the right begin right behind the words before the
  tab, without a gap; `write` leaves one of a space. A stop beyond the margin is honoured there, so that words may go off the page; `write` ends them at the text's edge. The other cases agree.
- **Pages beside LibreOffice's:** 339 of 430 files have as many, as before; tabs seldom change how many lines there are. In 151 files with tabs 170 of 290 pairs of words around a tab stand within two points of where LibreOffice has them. Those of the others that were looked at stand in tables
  or behind words of another font.
- **Checked:** 2742 paragraphs in 1020 files were given other stops, and none was lost when the files were read again. The two files with a damaged part are not saved.

**Lists of contents** (2026-12-30, [258-APP-0367](../issues-done/258-APP-0367-lists-of-contents-of-office-files.done)), from 1986 `.docx` files, 46 of them with such a field (`TOC`, ECMA-376-1, 17.16.5.68):

- **What a field says:** of 51 fields 45 name the styles of headings (`\o`; 38 of them levels 1 to 3), 47 have links (`\h`), 44 no numbers in the web view (`\z`), 36 the outline levels (`\u`), 6 other styles (`\t`), 4 captions (`\c`). One is a `w:fldSimple`.
- **Where it stands:** 33 are in a control with `w:docPartGallery w:val="Table of Contents"`, in 31 files, which has the title before the field. The title is mostly of a style `TOC Heading`, which is no heading. Without a control the title is a paragraph like any other.
- **The end of the field** (`w:fldChar w:fldCharType="end"`) mostly stands in a paragraph of its own behind the last line, which is seen as an empty one. Some fields end in the last line. A section may end in that paragraph (`w:sectPr`).
- **A line** is a paragraph of the style `toc N` with a stop at the right in itself, a `w:hyperlink` to a bookmark at the heading, `_Toc` and nine digits (eight in some; `__RefHeading___Toc…` in files by LibreOffice), and a field `PAGEREF` around the number. The number of a numbered heading is written before the words with a tab of its own.
- **Old lines are common.** Made anew from the headings as they are, 233 of 273 lines in 26 lists are the same but for the page. The others are the files' own: headings that were changed, added or taken out after the list was made last.
- **LibreOffice 24.2.7** opens the lists `write` makes as its own indexes with the title, the levels and the lines. Made anew there (`update()` over UNO), all lines have the same words but for three things: a tab within a heading is a blank then; the empty paragraph
  behind the lines is gone; and in two files (`1167.docx`, `1442.docx`) it reads a heading's number or a heading otherwise.
- **`w:dirty` of a field and `w:updateFields` in the settings** (17.16.18, 17.15.1.90) tell the next program to make the lines anew when it opens the file. `write` writes neither, for its lines are not old. A guess, not tried: Word asks the user before it does that.

**Numbers of captions** (2026-12-30, [258-APP-0372](../issues-done/258-APP-0372-captions-with-numbers.done)), from 1986 `.docx` files, 25 of them with fields that count (`SEQ`, ECMA-376-1, 17.16.5.56):

- **Where they stand:** in 14 files in the text; in 11 in text boxes, where in 9 the same field is there twice, in `mc:Choice` and in `mc:Fallback`. A program that counts all fields of the part counts those twice.
- **What they say:** a name and `\* ARABIC` nearly always; `\* ROMAN` in 2 files. One numbers its headings so (`\* MERGEFORMAT`), with a bookmark's name after that of the series in the lines of its contents, which repeats a number instead of counting. Names are words of the document's language, with accents (`ábra`) or a point (`Abb.`).
- **A bookmark may begin within the field,** between its beginning and its number, and end behind it (`0399.docx`, by an entry in a list of captions). `write` keeps such a field as it is, and with it its series.
- **The numbers written there are not always those a count gives:** of 10 files whose series stand in the text alone 3 have others, because they were cut out of longer ones (72 for the only figure; 3, 4, 5 for the first three).
- **The style** is `caption` in most, by its name and not its identifier. Some templates have one of their own (`CustomImageCaption`), which is a paragraph like any other here.
- **4 files refer to a caption** by a bookmark around its words and a field `REF`.
- **LibreOffice 24.2.7** opens such fields as `text:sequence`. It takes `figure` for its own series `Figure`, so large and small letters are one series there too. Opening a file does not count anew: a wrong number stays until the fields are updated.

## Numbers of headings

2026-12-30, [000-APP-0376](../issues-done/000-APP-0376-numbers-of-headings.done), of 1971 files that `write` reads (of 1986).

- **Files met:** 168 have headings, and 55 of these number some. In 45 of 49 looked at more closely one list numbers all levels. 20 say it in the headings themselves and not, or not only, in the styles. Nine have headings with and without a number.
- **Texts of levels:** mostly `%1`, `%1.%2` and `%1.`, then an empty text with `w:numFmt w:val="none"`; also `Chapter %1.`, `Problem %1.`, `第 %1 章`, letters, Roman figures, ordinals and bullets. Behind the number stand a tab (52 levels), nothing (21) or a space (12). One file has `w:isLgl`.
- **A list counts all of its paragraphs,** headings or not. So the numbers of headings are only known when the whole list has been counted.
- **The style of a list of contents' title** (`TOC Heading`) is made from Heading 1 and would take its number. Word gives it `w:numId w:val="0"`.
- **LibreOffice 24.2.7.2** has the same numbers in its text of these 55 files as `write` for 210 of 276 headings. The other 66 stand in 16 files: they are of a list of their own, which `write` shows without a number; have figures as `First` and `One`, or `w:isLgl`; come after a heading that a recorded change takes out,
  which LibreOffice counts and `write` does not; or have a field, a frame or no words, so that they could not be found in that text.
- **A first line's indent counts in the middle and at the right too** (`w:jc` `center`, `right` with `w:firstLine` or `w:hanging`), measured in LibreOffice's PDF of a file with each case. Words in the middle move by half of it.

## Lines, grounds and heights of tables

2026-12-30, [000-APP-0378](../issues-done/000-APP-0378-lines-and-grounds-of-tables.done). ECMA-376-1, 17.4 and 17.7.6. From 1973 files; 470 of them have 774 tables.

- **Who says the lines:** the table itself for 304 tables (181 files), its style for 298 (228), its cells for 264 (148); one table may have them from several. For 233 (142 files) neither the table nor its style says any, and 114 (71) have none at all, so Word shows them without lines.
- **Which lines:** `single` 22 304 times, `nil` 2958, `none` 723, `dashSmallGap` 584, `dotted` 89, `double` 82. Nearly all are half a point thick (`w:sz="4"`), then 2, 8, 6 and 12 eighths.
- **Grounds** of cells are in 229 tables (126 files), of the table in 29 (16). **Room in the cells** is mostly 0 above and below and 1.9 mm (108 twips) beside the words. Words in the middle or at the bottom: 180 tables (102 files).
- **Heights of rows:** 1660 without a rule, which means the least, 306 `atLeast`, 333 `exact`.
- **Styles with parts** (`w:tblStylePr`) are used by 33 tables in 27 files: 26 files have lines there, 25 letters, 19 grounds. The styles met most are `TableGrid` and `TableNormal`.
- **Which part a row or a cell has Word writes down itself** (`w:cnfStyle`). In all 285 rows and 277 cells that say it, it is what comes out if **every row of a repeated head** (`w:tblHeader`) is the first row, and the bands begin after the last of them. The standard (17.7.6) speaks of the first row only.
- **LibreOffice 24.2.7.2** shows five files with many such tables as `write` does: lines, grounds, heights, places of words.
- **The first words of a row's cells stand equally low** in LibreOffice, below the largest room above that one of the cells asks for, whatever the others say.

## Paragraphs of one style without room between them

`w:contextualSpacing` (17.3.1.9), in 1971 `.docx` files and with LibreOffice 24.2.7.2 (2026-12-31, [000-APP-0385](../issues-done/000-APP-0385-paragraphs-of-one-kind-without-room-between-them.done)):

- **Each side is its own paragraph's.** Of two of one style, each that has the word leaves out its own room at the side of the other. If only one has it, the other one's room stays: with 20 pt above and 30 pt below each, the two stand 30 pt apart where neither or
  only the second has it, 20 pt where only the first has it, and 0 where both have. LibreOffice draws it so in a `.docx` and in an `.odt` file, and so does `write`. A note called between two of them changes nothing.
- **How often:** 960 paragraphs in lists have it, and 501 others, 168 of these by themselves and not by their style. Outside of lists it takes room away in 18 files, between 163 pairs of paragraphs; 42 of the pairs are in cells of tables. In 7 pairs only one has it.
  The styles are `List Paragraph` (72 pairs), a style of headings of one file (47), `Normal` (41), `List Bullet` (2), `heading 1` (1).
- **What a list ends with counts too:** in 28 of the 163 pairs one of the two is an item and the other is not. So the room below the last item goes where the next paragraph is of the same style.
- **Styles are compared, not what they look like.** `write` has kinds, and several styles of a file are one kind. In 11 places two paragraphs of the text stand beside each other that are of one kind and of two styles, where at least one has the word. There the paragraph has to
  say in `write` that it is not close, and which room is 0.
- **A style that others are based on gives them the word.** If `Normal` gets it, the items of lists whose style is based on it stand close too, unless they say `<w:contextualSpacing w:val="0"/>`.
- **Beside LibreOffice:** of 23 distances between lines that this changed in those 18 files, 18 are now within 1.5 pt of what they are there, and none was before. The five others are nearer than they were.

## Lines and grounds of paragraphs

2026-12-30, [000-APP-0380](../issues-done/000-APP-0380-lines-and-grounds-of-paragraphs.done). ECMA-376-1, 17.3.1.24 (`w:pBdr`) and 17.3.1.31 (`w:shd`). From 1973 files.

- **Lines** are said by 146 paragraphs themselves (49 files) and by a style that is in use in 30 files; **a ground** by 208 paragraphs (53 files) and by such a style in 8.
- **Which:** `single` 389 times, `none` 44, `nil` 5. All four sides in 31 files, the bottom alone in 6, top and bottom in 4, the left alone in 1. A line between two alike (`w:between`) is in 3 files.
- **How far from the words:** mostly 1 pt above and below and 4 pt beside them, up to 31 pt.
- **An empty paragraph with one line above or below** is a rule by its look. In one file it has a colour of its own (`000000`), in others `auto`.
- **How LibreOffice 24.2.7.2 shows them,** from a sample with frames of every kind:
  - neighbours with the same lines and the same edges stand in one frame, with the room between them inside; so do neighbours with a ground alone. Other indents part them. The same lines with other grounds are one frame, each with its own ground;
  - a first line that stands out is in the frame; one that is set in does not move it;
  - a line below that two neighbours say is seen once, under the second;
  - at a side without a line the ground ends exactly at the text's edge: the room there counts for nothing;
  - at the end of a page the frame is closed, and it begins again on the next.

## References in the text

2026-12-30, [000-APP-0377](../issues-done/000-APP-0377-references-in-the-text.done). The fields are those of ECMA-376-1, 17.16.5.45 (`PAGEREF`) and 17.16.5.51 (`REF`).

- **Files met** (all 1986): 411 `PAGEREF _Toc…` in 37 files, nearly all in lists of contents; 2 other `PAGEREF`; 56 `REF` in 11 files, 47 of them to bookmarks that Word made (`_Ref…`), 27 of all with `\n`, `\r` or `\w`; one `NOTEREF`. None has `\p`, `\d`, `\f` or `\t`.
- **What they lead to:** 41 in 9 files say the number, the words or the page of a heading, a caption or a whole paragraph as `write` has it, and are references there. The others stay fields: numbers of items of lists, words of a part of a paragraph, places that are not in the file, lists of contents kept as they are.
- **Some are old:** in 3 of these files a field says another number than the caption or heading has now.
- **What LibreOffice 24.2.7.2 makes of them** ("Update all", then its text; levels `Chapter %1.`, `%1.%2.`, `(%3)`):

| Field | On a heading of level 1, 2, 3 | On a caption `Figure 1. A bridge` |
|---|---|---|
| `REF` | its words | what the bookmark is around: `Figure 1. A bridge`, `Figure 1` |
| `REF \r`, `REF \n` | `Chapter 1`, `1.1`, `(a)`: without the point at the end | nothing |
| `REF \w` | `Chapter 1`, `1.1`, `1.1.(a)` | nothing |
| `REF \p` | `above` or `below` | the same |
| `PAGEREF` | the page | the page |

- **A place that is not there** gives `Error: Reference source not found`.
- **Checked:** 147 files with a heading or a numbered caption were given references to up to four of them by `write`, with another word at the first of these. In LibreOffice with all fields updated 136 of the 145 that it finished have the same text as in `write`. In the other 9: fields of dates, a list of contents, a citation or check boxes that LibreOffice says otherwise (5), a sign in the paragraph itself (1),
  figures as `First`, which `write` counts as 1 (1), a file with fields of a form, where LibreOffice gives the words behind the number too (1), and one whose headings it counts otherwise, which was not looked into (1).
- **Two files stop LibreOffice for good** as soon as a paragraph of them says something else: 24.2.7.2 goes on laying them out without an end. One does so when plain words are put into the last paragraph of the original, the other with a `REF` written there by hand. So it is not what `write` makes of them.

## What LibreOffice does with a file

- **Its text of a file written anew** is that of the original in 1926 of 1969. In 24 of the others only spaces differ. For 6 there was no text to compare with. The remaining 13:
  - fields with a date or a time, worked out anew (2);
  - words after several `w:sym` of a note with a sign of its own come out in another order; in the file they stand right (1);
  - a paragraph with `w:framePr` is left out if its style is not in the file (1);
  - cells covered by a joined one still give their words, which are not written again (1);
  - an empty cell that a tracked change took out (1);
  - other readings of controls, fields and frames that depend on the runs around them (7). One of them doubles the first letter of a control that is bound to data.
- **Its text export has the words of covered cells** (`w:vMerge` without `restart`), which are not on the page.

## Pictures

- **A picture inside the file is `r:embed`, one beside it `r:link`** in `a:blip`, both with an identifier of the part's relations; the second one has `TargetMode="External"`. The kind of a part is said in `[Content_Types].xml`, by the end of its name (`Default`, letters of either size) or by its whole name (`Override`).
- **SVG stands beside another picture:** a real file has a PNG in `a:blip` and the SVG in an extension of it, `asvg:svgBlip` (file 1854 of the sample). An SVG alone has no place there, so `write` leaves it beside the file.
- **What is in 1986 real files:** 305 have pictures: WMF 474, PNG 232, JPEG 126, EMF 46, GIF 38, TIFF 7, `wdp` 7, SVG 2. `write` shows pictures of 153 of them in the text; the others have theirs in older shapes (VML, 42 files), headers and footers (35), objects (35), frames beside the text (27) and lists' signs (20). All 385 of them but 3 went into `.odt` files, and LibreOffice 24.2.7 shows each PNG, JPEG, GIF and TIFF there, in its proportions (2026-12-26, [258-APP-0350](../issues-done/258-APP-0350-pictures-go-into-the-files.done)).
- **How large they are there:** of those 385 pictures, 257 have another width than their dots give at 96 an inch (2026-12-26, [258-APP-0352](../issues-done/258-APP-0352-pictures-as-large-as-their-file-says.done)). `wp:extent` says it in units of which 914 400 are an inch, a VML shape in its `style` (`width:204pt;height:54.75pt`). It is the size on the page after cropping: `a:srcRect`, or `cropleft` and its like, then takes a part of the picture, so its proportions are not those of its dots.
- **Pictures that are not in a line** (`wp:anchor`, 2026-12-30, [258-APP-0371](../issues-done/258-APP-0371-pictures-at-the-edge-of-the-text.done)): 65 of the 1986 files have them in their text. What is around them: `wrapSquare` 41 (`bothSides` 31, `largest` 9, `left` 1), `wrapTight` 11, `wrapThrough` 9, `wrapTopAndBottom` 17, `wrapNone` 27.
  - **Where they stand:** 52 at an offset from the column (40), the sheet (5), the margin (4) or a letter (3), a few by a word (`right`, `left`, `center`). Of those at an offset 34 are nearer to the left edge of the text, 14 to the right one, and 4 stand in the middle. 31 of them leave room for words at one side only (1/13 of the text's width or more), 8 at both, 13 at none.
  - **How high:** 24 begin below the top of their paragraph, 11 at it, 7 above, 6 at a height of the page.
  - **`wrapText` names the side of the words,** not of the picture: `left` has the words at the left (20.4.3.7).
  - Beside LibreOffice 24.2.7, looked at in PDF: the pictures at an edge stand at the same edge there, in all files that were looked at. One in the middle has words at both sides there.
- **From what the places are measured** (2026-12-30, [000-APP-0381](../issues-done/000-APP-0381-pictures-at-places-of-their-own.done)), of 105 such pictures in the texts of 1973 files:
  - across: from the column 79, the sheet 15, the margins 8, a letter 3; 83 of them by a length, 22 by a word;
  - down: from the paragraph 75, the sheet 20, the margins 7, the line 3; 94 by a length, 11 by a word;
  - around them: `wrapSquare` 41, `wrapTopAndBottom` 17, `wrapTight` 11, `wrapThrough` 9; behind the words 17, over them 10.
- **How LibreOffice 24.2.7.2 places them,** from the PDF files of 57 files with such pictures:
  - In 30 files all of them stand where `write` has them, within 4 pt across and 12 pt down.
  - In a cell it moves a picture until it is inside the cell and the sheet: 38 pt up in 0370, 106 pt to the left in 0388. 20.4.2.3 says of `layoutInCell="1"` that the cell grows for it. `write` leaves it where the numbers say.
  - Pictures that overlap by their numbers and take room lie over one another there (0846). `write` puts the later one below the earlier.
  - Words stand beside a picture there in less than 72 pt of room (1263, 1334).
- **Text boxes** (2026-12-31, [000-APP-0383](../issues-done/000-APP-0383-text-boxes.done)). 160 of the 1971 files that open have some that stand at a place of their own, 314 in all. Of the others 87 are in groups (75 files), 48 in the line of words (31), 17 have words from top to bottom, 7 are turned, 8 are ellipses.
  - **A colour of the theme with `a:shade`** is darkened in light, not in its number: each part goes by sRGB's curve to light, is multiplied, and goes back. So `4F81BD` with 50000 is `385D8A`: that is the line of 39 older shapes in 0065, a file whose first accent is `4F81BD`. LibreOffice 24.2.7.2 draws `3A5F8B` for such a shape.
    The part for older programs (`mc:Fallback`) of 87 shapes that say no other line has another, darker colour there (`243F60` for the same), so it does not tell which of them Word shows.
  - **An older shape** (`v:shape`) has a `v:shapetype` before it with a `v:stroke` of its own. That one says how lines are joined, and nothing of the line's kind.
  - **Room above a box's first paragraph** that is automatic (`w:beforeAutospacing`) is left out by LibreOffice (1004). `write` keeps it.
- **Stretched, cut, mirrored and turned pictures** (2026-12-31, [000-APP-0386](../issues-done/000-APP-0386-pictures-stretched-cut-mirrored-and-turned.done)), of 291 pictures (`pic:pic`) in the texts of 1959 files whose parts could be read:
  - 54 in 27 files have other sides than their dots give, by more than 1 % and a dot; 46 of them, in 25 files, by more than 5 %.
  - 12 in 10 files are cut (`a:srcRect`). The numbers are 100 000ths of a side; they may have a part behind a point (`4912.16291820521`), and less than 0 is room around the picture (0065, 1175).
  - 10 in 10 files are turned (`rot` of `a:xfrm`, 60 000ths of a degree, clockwise), by 10.7° to 320.3°. 2 are mirrored (`flipH`: 0777, 1763).
  - Of 242 pictures of the older kind (VML) 3 are cut, 1 is turned, none is mirrored.
- **The sides of a turned picture:** `wp:extent` and `a:ext` are both those before it is turned, in all of these files. `wp:effectExtent` is how far the corners go beyond them, half of the difference on each side, and 0 where the turned one is narrower. `wp:posOffset` is of the sides before it is turned:
  LibreOffice 24.2.7.2 has the middle of the turned picture where the middle of these is (1739, 1483).
- **One in the line of words** gets the room of its corners from LibreOffice, no more.
- **Nine of the turned pictures beside LibreOffice's,** from the PDF files of both: as large within 2.2 pt, and at the same place within 2.3 pt. Two that stand in the line of words (0641, 1740) begin 12 and 36 pt farther to the left in `write`. A picture wider than the text (1030: 441.9 pt in 425.2) `write` makes as wide as the text.
- **PNG pictures with interlaced rows:** 15 in 13 files. GIF ones and these are decoded since 2026-12-31: [knowledge/71](71-gif-and-interlaced-png-pictures.md).

## Letters farther apart or closer

- **`w:spacing` in `w:rPr`** is how much is added after each letter, in 20ths of a point, less than 0 for closer (ECMA-376 part 1, 17.3.2.35). The element of the same name in `w:pPr` is another one: the room around a paragraph and the height of its lines.
- **How many real files have it** (2027-01-01, [000-APP-0422](../issues-done/000-APP-0422-letters-farther-apart-or-closer.done)), of 1986: 171 in `styles.xml`, mostly in kinds that no paragraph of theirs has; 30 in the text, 11 in feet and 4 in heads of pages. In 36 files letters of the text stand so: 27 172 letters by what their own words say, 2 400 by their kind. The most frequent values are 5 (10 files), -4 and 4 (5 each); the least is -74, the greatest 200.
- **LibreOffice 24.2.7.2 does as the standard says.** From places of letters in its PDF files less the width that the font has for them: 30 gives 1.48 points, -5 gives -0.25, 36 and 34 give 1.78 and 1.69, 56 gives 2.77.
- **`write` beside it:** in `write`'s PDF files of these 36 files the lines with the same words as LibreOffice's are off in width by 3.62 % before and 0.50 % after in 0965, 15.20 and 0.13 % in 0233, 2.78 and 0.29 % in 0369, 1.57 and 0.08 % in 0224, 1.17 and 0.10 % in 1405: these have the same letters in both. Where the fonts differ (Calibri is Carlito there and Arimo here) the widths say nothing of the room between letters: 1408 and 1311 are farther off than before. The number of pages is the same as before in all 36.
- **Others that change letters,** not shown by `write`: `w:position` (higher or lower) in the styles of 38 files and the text of 22, `w:w` (wider) in 21 and 6, `w:kern` (pairs of letters closer) in 474 and 34.

## Addresses that lead from the file's directory

2026-12-31, [000-APP-0387](../issues-done/000-APP-0387-gif-and-interlaced-png-pictures-and-links-from-elsewhere.done). A relation with `TargetMode="External"` and a relative `Target` leads from the directory the file is in, so it has to be changed when the file is saved in another one.

- **How many real files have them:** 5 of 1971 have links or linked pictures of that kind: `relative.docx`, `New/test.docx`, a mail address that lost its `mailto:` (`../2007/…@…`), and linked pictures beside the file in 2.
- **Others are not addresses of a file:** what a chart was made from (`Book1`, `Chart%20in%20Microsoft%20Word`; 4 files), and the template (`Normal.dotm`; 1). `write` leaves them.
- **No field has one** (`HYPERLINK`, `INCLUDEPICTURE` and the like) in these files.

## Pandoc

- It takes an indented paragraph of the style `List Paragraph` without a number for a block quote. So an item of two paragraphs is, for pandoc, an item and a quote. The words of 150 Markdown files of this repository, turned into `.docx` by `write`, are all there in its reading; kinds of paragraphs differ in 37, all by this.

## Changing a file without spoiling it

- **An untouched block stays as bytes.** Six random changes in each of 1971 files: 11 814 of 11 826 were saved without a loss. The 12 are two files with a damaged part that is not the text: they open, and are refused when saved. Of 71 803 blocks nobody touched, 396 were written anew, because beside what was changed they would have been read as something else.
- **Write, read again, compare** ([58](58-opendocument-texts-changed-in-place.md)) works here as well. The random documents had no links to headings at first, so a mistake there was found only by a real text of the repository: what random tests do not make, they do not check.

## Time and memory

- A novel of 3.3 MB opens in QEMU (TCG) in 2.3 s and is saved in 1.5 s after one more letter; 110 000 paragraphs take 2.2 s and 1.3 s.
- **28 MB of text in 9000 paragraphs,** near the bound of 32 MiB, needs 284 MiB at most on the host while it is saved with all of its words made bold; `write` may take 384. In QEMU with 1 GiB it opens in 4.4 s and is saved so in 8.9 s.
- XML grows faster than the text: 8 MB of short paragraphs are a part of 39 MB. Such a file could be written and then not opened again, so it is told before a save.
