# OpenDocument texts changed in place

What [258-APP-0341](../issues-done/258-APP-0341-opendocument-texts-both-ways.done) learned while teaching the document editor `write` to read, change and save `.odt` files (`write/src/odt`). How it does so: [docs/write/odt.md](../docs/write/odt.md). Measured on 2026-12-25 in a container on x86-64 with LibreOffice 24.2.7 and pandoc 3.1.3.

**Sources:** the schema of [OpenDocument 1.3, part 3](https://docs.oasis-open.org/office/OpenDocument/v1.3/os/part3-schema/OpenDocument-v1.3-os-part3-schema.html) (OASIS Standard, 2021-04-27); LibreOffice's sources of 24.2.7.2 and its behaviour; 362 sample files (`.odt`, `.ott`) out of ten packages of PyPI (267 of them appy's), last written by OpenOffice.org (168), LibreOffice (177), docutils (13), NeoOffice (3) and odfpy (1). The files have licences of their own and are not in the repository; `tests/data/write/libreoffice.odt` is our own text, saved by LibreOffice.

## Files met

- **The prefixes of XML names are not given.** Programs that write with Python's ElementTree (docutils) say `ns0:p` for `text:p`. Names have to be read by their spaces, or renamed first.
- **Absolute names of ZIP entries** (`/Configurations2/statusbar/`) are in 128 of appy's 267 files. `mind::zip` refuses such an archive, as it must for a package that is unpacked onto a disk, so `write` does not open them either. For the checks below the names were made plain.
- **A cell over several columns is followed by `table:covered-table-cell`** for the places it takes itself. Counted as cells of their own, they shift the row. Some generators leave them out.
- **Space.** Several spaces, tabs and ends of lines in a row are one space, across the marks of changes, bookmarks and spans too. So a space at a paragraph's beginning, or after something that is no letter, has to be written as `<text:s/>`.
- **A list may go on after a paragraph:** `text:continue-numbering`, `text:continue-list` and `text:start-value` all say so, and LibreOffice writes `text:style-override` on an item when a list in another one is of another kind. A numbered list inside of a list of another style goes on with the numbers of the one before it, in LibreOffice, unless its first item says `text:start-value="1"`.

## Lists that are there for their level alone

After a plain paragraph LibreOffice writes a list that goes on at its second level as an outer item with nothing but the inner list in it, and `text:continue-numbering="true"` on the outer list. How LibreOffice 24.2.7 counts such lists was seen from the plain text it makes of 15 small texts (2026-12-26, [258-APP-0349](../issues-done/258-APP-0349-inner-lists-of-odt-files-that-go-on.done); they are the cases of `inner_lists_go_on` in `tests/write_odt_host.rs`):

- **An item that begins with a list shows no sign.** It is not counted if an item of its level was counted before, in its list or in the one that goes on. If none was, it takes the first number: the next item is 2.
- **The inner list goes on with the numbers of its level**, across plain paragraphs if the outer list goes on, and after an item with words in the same list. It begins at 1 again if an item of a higher level came between. A second list in the same item begins at 1.
- **Without effect:** `text:start-value` on such an outer item, and `text:continue-numbering` on an inner list whose outer one does not go on.
- **A paragraph after the inner list** in such an item has no number.
- **An empty `<text:list-item/>`** is not counted at all. `write` shows an empty paragraph with a number there.
- **A level the list's style does not have** gets numbers (`1.`) in LibreOffice. `write` takes the last level the style has.
- **How often:** 15 of 442 files have such items: 11 of the 362 samples and 4 of the 80 that LibreOffice made of `.docx` documents.
- **Checked:** the numbers of paragraphs in 441 files are those of LibreOffice's text (one it does not open), but for headings' own numbers in 3 files, a level without a style in 2, and lists with something taken out in 2, where LibreOffice counts the items taken out as well.

## What LibreOffice does with a file it reads and saves

- **A link's title** is kept only from `office:name`. `office:title`, which the schema has too, is dropped. Pandoc writes `office:name`.
- **Automatic styles are made anew** and get names such as `P1`, `T1`, `L1`; their named parents stay. A named style the program does not know falls to `Standard` if `styles.xml` does not have it, so a style that is used has to be written there.
- **Dropped:**
  - a table inside of a footnote, with all its words;
  - links that lead nowhere;
  - a picture's title where it has no words beside it: the title becomes the words.
- **Merged:** an item that begins with a list, with the item of that list. A column of a table that no cell has for itself goes.
- **Added:** an empty paragraph after a table that ends the document.
- **Dates and numbers of fields** are written in the program's language (`1/2/26`), beside the value that has none.
- **Its links to headings** are `#1.The words|outline`, with the heading's number in front.
- **One of 1000 random documents ended it** (a fault of its layout). It also stops after about 250 files in one run of `soffice --convert-to`: 40 at a time went through.

## Comments

In the files and in LibreOffice 24.2.7 (2026-12-26, [258-APP-0346](../issues-done/258-APP-0346-comments-in-write.done)):

- **In the files:** 139 of the 362 have 433 comments, and none has an end: all are on a place. 301 say nothing of themselves, 132 have `loext:resolved`. Eight have a list in them.
- **What LibreOffice writes:** a comment on words gets a name (`office:name="__Annotation__1_…"`), one on a place none. `loext:resolved` stands on each. The date has no zone, and there are initials (`meta:creator-initials`).
- **An answer** has `loext:parent-name`, the name of the comment it answers, so a chain of answers stays a chain. The comment on a place has no name, and so its answers come loose when such a file is saved. A place with answers has to be a range with nothing in it.
- **Order:** the beginnings of ranges are written in the reverse order of their ends. Loading and saving keeps that order. Comments on places keep theirs.
- **A comment over two paragraphs, or in a footnote,** is read and written.
- **Ranges that begin in one cell and end in another, or outside of the table,** lose their range: the comment is on a place after that.
- **A comment without a date** gets `0000-00-00T00:00:00` when it is written as `.docx`.

## Recorded changes

In LibreOffice 24.2.7 (2026-12-26, [258-APP-0347](../issues-done/258-APP-0347-tracked-changes-in-write.done)). The 362 files have few: 108 regions of words put in and 2 of words taken out. So the 80 of the 1986 `.docx` test documents that have changes were turned into `.odt` by LibreOffice: 264 regions of words taken out, 256 of words put in, 4 of both, 124 of other looks, 253 of a kind ODF has no name for (`text:UnknownChange`; in the `.docx` files these are other looks of paragraphs).

- **What was taken out stands beside the text,** in `text:tracked-changes` before it, with a `text:change` at its place. What was put in stands in the text between two marks. All marks stand within paragraphs, headings, links or controls, none between blocks.
- **A region has one paragraph more than ends that were taken out.** Words alone are one `text:p` (168 of 264), words with one end two paragraphs or headings (75). Lists stand in it with their items; no region had a table.
- **Which style the paragraph in the text has:** that of the region's first piece, if words of it are left before the mark; else that of the last one.
- **Words put in and taken out again** are one region with a `text:deletion` and a `text:insertion`.
- **A list from the region to the text** goes on with its numbers only if its parts are tied: the first one gets an `xml:id`, the others name it in `text:continue-list`. Without that the numbers begin again after the mark. The names have to be ones that the file has not had yet: `write` counted them from one at each save, and a list tied at the second save named itself (258-APP-0362; seeds 338, 578, 1931 and 2689 of `files_with_changes_are_changed`).
- **Numbers that go on after a plain paragraph** are written by LibreOffice as a list with an outer item that has nothing but the inner list, and `text:continue-numbering`: see the lists above. `write` took that outer item for one of its own until 258-APP-0349.
- **`text:track-changes`** says whether changes are recorded from now on; without it they are. LibreOffice turned a text with a bare `<text:tracked-changes>` into a `.docx` file with `w:trackRevisions`. It took the element with nothing in it as well: of 100 documents of `write` it had the switch as the file says in all, 18 of them without any change (2026-12-26, [258-APP-0348](../issues-done/258-APP-0348-changes-recorded-while-editing.done)).
- **Text that was taken out has fields of its own.** A `text:date` or `text:creator` within a region's paragraph is not that of the change: only those within `office:change-info` are. `write` had taken them for it until 258-APP-0348.
- **Moved words** get `loext:move-id`, which nothing here reads.
- **Checked:** the 80 files, written anew by `write` and read by LibreOffice, have the words of its own files, with all accepted and with all taken back, in 160 of 160 comparisons. In 6 the numbers of lists differ, for the reason above or because a list is broken off by a paragraph that was taken out.

## Pictures

Made and looked at with LibreOffice 24.2.7, turned into PDF (2026-12-26, [258-APP-0350](../issues-done/258-APP-0350-pictures-go-into-the-files.done)):

- **A frame without a size is a square of 0.2228 inches,** whatever the picture in it: LibreOffice does not look at the picture for it. With `style:rel-width="50%"` and `style:rel-height="scale"` alone it is a square of half the text's width. With `svg:width` alone its height is 0.016 inches. Only `svg:width` and `svg:height` together give the picture as it is; `style:rel-width` beside them is then followed in the right proportion.
- **Of 42 pictures in 8 real files,** 33 have another width than their dots give at 96 an inch ([258-APP-0352](../issues-done/258-APP-0352-pictures-as-large-as-their-file-says.done)).
- **The note of a JPEG about how its camera was held is not looked at** (EXIF orientation 6): the photo lies on its side in the document. A photo has to be turned before it goes into a file.
- **TIFF, WebP, SVG and BMP** in `Pictures/`, named in the manifest with their kinds, are shown like PNG, JPEG and GIF.
- **A file's name with a link and one with a picture inside look alike:** `xlink:href="Pictures/a.png"` is a part of the archive, `../a.png` a file beside it.

## The sheet and its margins

Measured on the 362 sample files and with LibreOffice 24.2.7, whose PDF files were measured by `pdfinfo` and `pdftotext -bbox` (2026-12-26, [258-APP-0354](../issues-done/258-APP-0354-the-documents-own-paper.done)):

- **Where it is said:** a paragraph's style names a kind of pages (`style:master-page-name`), that names a layout (`style:page-layout-name`), and the layout has the size and the margins. A text that names none is on the first `style:master-page`, which is `Standard` in 361 files. 338 files have one kind of pages; in 116 a style names one.
- **Two kinds of pages may share a layout,** and only one of them have a footer (docutils writes so). So the same margins leave another room for the text on each.
- **Sizes and margins met:** A4 as 20.999 × 29.699 cm in 177 files, Letter in 113, A4 as 21 × 29.7 cm in 46. Margins of 2 cm on all sides in 310. 32 files have a header, 38 a footer, one has columns.
- **A header takes room within the margins.** With a margin of 20 mm above, the text begins at 20.2 mm without a header; at 30.0 mm with one of a line of 12 points and `fo:min-height="0cm"`, `fo:margin-bottom="0.499cm"` (the line is 4.9 mm high); at 34.9 mm with two lines; at 25.2 mm if the header says neither.
- **`fo:min-height` includes the space beside the text:** with 3 cm and 0.499 cm it begins at 50.2 mm, 30 mm below the margin. `svg:height` does the same.
- **`fo:margin` beside `fo:margin-left`:** of `fo:margin="30mm" fo:margin-left="10mm"` LibreOffice takes 30 mm at the left, and nothing of it above.
- **Checked:** the size that `write` reads is that of LibreOffice's pages for all 31 papers that the files have (one file gave no PDF). 181 files whose paper `write` changed to 200 × 260 mm have such pages in 178 of LibreOffice's PDF files; two have a page of another kind besides, and one gives none.

## Room between paragraphs and the height of lines

Measured with LibreOffice 24.2.7 on small files of Liberation Serif at 12 points, whose PDF files were read by `pdftotext -bbox` (2026-12-26 and 27, [258-APP-0355](../issues-done/258-APP-0355-how-each-kind-looks.done), [258-APP-0356](../issues-done/258-APP-0356-styles-of-office-files.done)).

- **In an `.odt` file the room below a paragraph and that above the next one are added:** 20 and 30 points make 50, unless the file's settings say otherwise. With `<config:config-item config:name="AddParaTableSpacing" config:type="boolean">false</config:config-item>` in the set `ooo:configuration-settings` of `settings.xml` it is the larger one, 30. The prefix `ooo` has to be declared (`http://openoffice.org/2004/office`), or the set is not read.
- **In a `.docx` file it is the larger one,** as ECMA-376 asks (17.3.1.33), if the file has a part of settings, an empty one too, whatever `compatibilityMode` it says. They are added if there is no such part, or if it has `w:doNotUseHTMLParagraphAutoSpacing`. Of 1980 real files 55 have no settings and 26 say the latter.
- Pages of `write` have the larger of the two, and the files it makes say so. It does not look at what another program's file says of it.
- **A line of 200 %** is 27.6 points high where one of 100 % has 13.8. The first line of such a paragraph stands as if it were of 100 %.
- **Exactly 30 points** are 30.0. **At least 30 points** are 30.0 too for letters that need less, and what is more than they need is above them.
- **Room, lines and indents of a paragraph alone** (2026-12-27, [258-APP-0358](../issues-done/258-APP-0358-looks-of-single-paragraphs.done)) are in its automatic style. Of 1086 changes of them in 362 files none was lost when the files were read again.
- **Where recorded changes took paragraphs out,** what was taken out stands beside the text with styles of its own, and its last words in one paragraph with what follows. How that paragraph stands is said by the style of only one of the parts. In 6 of 12 000 random documents with such changes a paragraph's look was lost, which `write` tells before a save.
- **Widths of tables** (2026-12-27, [258-APP-0359](../issues-done/258-APP-0359-widths-of-table-columns.done)), from 362 files, 173 of them with 425 tables: 373 say the width of each column (`style:column-width`), and their sum is the table's `style:width` in all. 262 say it in
  parts too (`style:rel-column-width`), which are the same shares in all of them. 271 are as wide as the text (`table:align="margins"`), 143 stand at the left, 3 in the middle; 71 say a part of the text's width (`style:rel-width`).
  `style:use-optimal-column-width` is in none.
- A table that says both `style:width` and `style:rel-width` is one of that part of the text's width for LibreOffice 24.2.7: saved again it says the part alone. 457 tables in 169 files were given other widths and places, and none was lost when the files were read again.
- **Tab stops** (2026-12-27, [258-APP-0361](../issues-done/258-APP-0361-tab-stops.done)), tried with small files in LibreOffice 24.2.7, whose PDF files were read by `pdftotext -bbox`:
  - **From where they are counted** is said by `TabsRelativeToIndent` in the settings. `true`, or nothing: from the paragraph's left indent. With an indent of 30 mm a stop at 50 mm is 80 mm from the text's edge, and tabs without a stop go to 50, 70 and 90 mm
    with a distance of 20 mm. `false`: from the text's edge, so to 50 mm, and to 40 and 60 mm.
  - After the last stop of its own a paragraph's tabs go by multiples of the distance (`style:tab-stop-distance`), not by the distance from that stop.
  - Where the first line stands out of the others, the place where those begin is a stop as well.
  - **An empty list of stops says that there are none,** though the style it is based on has some. 48 of the 75 lists in the texts of 362 files are empty.
  - **Rare in real files:** 139 tabs in 26 of 362 files, 47 paragraphs with tabs and stops of their own. All 23 stops there are at the right, 19 with dots.
  - 922 paragraphs in 241 files were given other stops, and none was lost when the files were read again.

## Pandoc

- It reads `☐ ` and `☒ ` at an item's beginning as boxes, and writes them so, but not `☑ `.
- Program's texts, quotes and rules are read by the names of styles (`Preformatted Text`, `Quotations`, `Horizontal Line`), as LibreOffice names them.

## Changing a file without spoiling it

- **Keep the bytes, not the document.** Each block of `content.xml` is known by its range, and an unchanged one is written as that range. Of 362 files opened and saved, 362 are the same in every part but the date and the program's name.
- **What cannot be edited is a thing with its XML in it.** Fields and frames stand in the text as one character each.
- **Write, read again, compare.** What a style says of a paragraph depends on its parents, the list, the cell and the paragraph beside it, so whether a block says what is meant is only known when it is read. A block that says something else is written with less of the file's own. This found nearly all mistakes of the writer: 60 000 random changes of random documents, and three changes in each of the 362 files, all without a loss now.
- **The same text in another program:** LibreOffice's plain text of the files written anew as a whole is that of the originals in 352 of 357. Of the others, one has the time of day in a field, one has a number of its own for a heading (which `write` tells is not kept), two have a row without cells, and one LibreOffice opens only as written anew.

## Time and memory

- A novel of 3.3 MB is an `.odt` file of 32 KB when it repeats itself. In QEMU (TCG) it opens in 1.5 s and is saved in 0.9 s, faster than as Markdown (2.9 s and 5.0 s): a changed paragraph alone is looked at anew.
- **A large document is held several times while it is saved:** as it is, as it is meant, as text, and as what was read again; what can be undone and what was copied come on top. A document of 28 MB of text needed 282 MiB with all of its paragraphs changed. Two things helped: the new text is not copied while its parts are put together, and the memory is asked for before the work begins.
- **An allocation that fails ends the program.** So a save asks for its memory in one piece first, and refuses if there is none. That was seen on a machine of 512 MiB; with 1 GiB the same document is saved.
