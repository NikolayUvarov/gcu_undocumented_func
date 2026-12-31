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
- **`style:rel-width` is of the text's width only in a frame that is in the line.** One of `35%` in a text 6.496 inches wide is 2.27 inches wide for LibreOffice 24.2.7 with `text:anchor-type="as-char"`, and 2.97 with `char` or `paragraph`; `20%` are 1.30 and 1.68 (2026-12-30, `pdfimages -list` of the PDF it makes; the sheet is 8.27 inches wide). The words of OpenDocument (19.514.2) are "relative to the width of the page or window". With `svg:width` alone both are as wide as it says.
- **Two frames at the same edge of one paragraph** lie over one another in LibreOffice 24.2.7. With its own `loext:allow-overlap="false"` in both styles they stand one below the other, but then two at opposite edges do too, so `write` does not say it. `allowOverlap="0"` of a `.docx` file it does not follow.
- **Frames with pictures that are not in the line:** 9 of 362 real files have 19 of them: 13 without words beside them (`style:wrap="none"`), 4 with words at both sides (`parallel`), 2 that say nothing of it.
- **A frame at a place of its own** (2026-12-30, [000-APP-0381](../issues-done/000-APP-0381-pictures-at-places-of-their-own.done)) says `style:horizontal-pos="from-left"` and `style:vertical-pos="from-top"` in its style, and how far in its own `svg:x` and `svg:y`. Without the first two LibreOffice 24.2.7.2 does not look at the lengths. Behind the words is `style:wrap="run-through"` with `style:run-through="background"`.
- **Stretched, cut, mirrored and turned pictures** (2026-12-31, [000-APP-0386](../issues-done/000-APP-0386-pictures-stretched-cut-mirrored-and-turned.done)). None of 47 pictures in 362 files is so. What LibreOffice 24.2.7.2 writes for those of 17 `.docx` files that have some:
  - `svg:width` and `svg:height` are the sides before it is turned. `draw:transform="rotate (a) translate (x y)"` turns it around its upper left corner, by `a` radians against the hand of a clock, and then moves that corner. There is no `svg:x` and `svg:y` then. A tiny `skewX` may stand before it.
  - With `text:anchor-type="as-char"` the room of its corners stands on the line, with its left edge where the words before it end.
  - `fo:clip="rect(top, right, bottom, left)"` in the style has lengths of the picture's own size. That is its dots by the dots an inch its file says (`pHYs` of a PNG, the JFIF part of a JPEG), else 96 an inch. So it was for the cut pictures of 8 files.
  - `style:mirror="horizontal"` is `flipH`.
  - **A turned frame in the line that has no `draw:style-name` loses its corners:** LibreOffice cuts it off at the sides it had before. With an automatic style, even one that says no more than `style:mirror="none"`, it is whole.
- **Text boxes** (2026-12-31, [000-APP-0383](../issues-done/000-APP-0383-text-boxes.done)), with LibreOffice 24.2.7.2:
  - **A `draw:frame` whose automatic style has no `style:parent-style-name`** is a drawing there and not a frame: its lists lose their look, a table in it is lost, and its line is `draw:stroke` and `svg:stroke-*`, not `fo:border`. Made from the style `Frame` it is a frame.
  - **`svg:width` may be a size that was never laid out,** as 0.0161 in beside `style:rel-width="61%"` in `unoconv_001_document-example.odt`. LibreOffice shows it with 61 % of the text's width.
  - **How high:** `fo:min-height` in the `draw:text-box` is the least, and 0.5 mm there is what it writes for one that is as high as its words. Without it `svg:height` is the height.
  - Of 362 files 7 have text boxes, 14 in all.

## The sheet and its margins

Measured on the 362 sample files and with LibreOffice 24.2.7, whose PDF files were measured by `pdfinfo` and `pdftotext -bbox` (2026-12-26, [258-APP-0354](../issues-done/258-APP-0354-the-documents-own-paper.done)):

- **Where it is said:** a paragraph's style names a kind of pages (`style:master-page-name`), that names a layout (`style:page-layout-name`), and the layout has the size and the margins. A text that names none is on the first `style:master-page`, which is `Standard` in 361 files. 338 files have one kind of pages; in 116 a style names one.
- **Two kinds of pages may share a layout,** and only one of them have a footer (docutils writes so). So the same margins leave another room for the text on each.
- **Sizes and margins met:** A4 as 20.999 × 29.699 cm in 177 files, Letter in 113, A4 as 21 × 29.7 cm in 46. Margins of 2 cm on all sides in 310. 32 files have a header, 38 a footer, one has columns.
- **A header takes room within the margins.** With a margin of 20 mm above, the text begins at 20.2 mm without a header; at 30.0 mm with one of a line of 12 points and `fo:min-height="0cm"`, `fo:margin-bottom="0.499cm"` (the line is 4.9 mm high); at 34.9 mm with two lines; at 25.2 mm if the header says neither.
- **`fo:min-height` includes the space beside the text:** with 3 cm and 0.499 cm it begins at 50.2 mm, 30 mm below the margin. `svg:height` does the same for a line, but is a fixed height (next section).
- **`fo:margin` beside `fo:margin-left`:** of `fo:margin="30mm" fo:margin-left="10mm"` LibreOffice takes 30 mm at the left, and nothing of it above.
- **Checked:** the size that `write` reads is that of LibreOffice's pages for all 31 papers that the files have (one file gave no PDF). 181 files whose paper `write` changed to 200 × 260 mm have such pages in 178 of LibreOffice's PDF files; two have a page of another kind besides, and one gives none.

Parts on papers of their own (2026-12-31, [000-APP-0384](../issues-done/000-APP-0384-sheets-of-two-sizes-in-write.done)), with LibreOffice 24.2.7.2:

- **A paragraph or a table whose style names a kind of pages begins a page of that kind,** and what follows goes on on it. The name may be on the paragraph's own automatic style or on a named one above it.
- **None of the 362 files has kinds of pages with other sizes or margins** in its text; 16 use two kinds. So the reading was tried on 50 files that LibreOffice made of `.docx` ones: it calls the parts' kinds `Converted1`, `Converted2` and so on. Of these 49 have pages of LibreOffice's sizes in its order in `write`; the other is `1063`, whose sheet has no room for text.
- **The first paragraph's style says which head and foot the first pages have.** With that paragraph taken out and nothing else done LibreOffice shows neither (tried with `docutils_007_odt_header_footer.odt`). `write` gives the name to the paragraph that is the first now.
- **Checked:** LibreOffice opens the 6 of 300 random documents that have made kinds of pages, `Wmp1` with the layout `Wpl1`, with the same sizes in the same order. The text with a table on a sheet on its side has the same three pages, with the same words on each, from the `.odt` and from the `.docx` file.

## Heads and feet of pages

Measured with LibreOffice 24.2.7 on 35 small files and on 362 sample files, whose PDF files were read by `pdftotext -bbox` (2026-12-29 and 30, [258-APP-0364](../issues-done/258-APP-0364-heads-and-feet-of-odt-files.done)). The small ones have margins of 20 mm and Liberation Serif at 12 points, a line of which is 4.87 mm high.

**How high their room is:**

- **It is the greater of `fo:min-height` and the words with the space beside them.** At least 20 mm and a space of 5: the text begins at 40 mm. At least 0 and a space of 5, one line: 30.0. At least 10 and a space of 5, five lines: 49.5. Without `style:header-style` the space is 0: 25.2.
- **`svg:height` is a fixed height.** Words that need more are cut off, and do not move the text.
- **With `style:dynamic-spacing="true"` it is the greater of `fo:min-height` and the words alone:** they take the space first. At least 20 mm with a space of 19, one line: the text begins at 40.2 mm; five lines: 44.5. Without that word one line needs 44.0 there.
- **The words of a foot begin at the top of its room,** right below the space. So `fo:min-height` as high as the room is to be, a space 1 mm less than that, and dynamic spacing put both the text and the words of a head and of a foot where a program wants them.

**On which pages they are shown:**

- **`style:header-first` and `loext:header-first` are both read,** in files of version 1.2 and of 1.3. The order in a `style:master-page` is that of the schema of 1.3: `header`, `header-left`, `header-first`, `footer`, `footer-left`, `footer-first`. `-left` means even pages.
- **A head of the first page without a foot of the first page takes the foot of all pages from it,** if the file has them as `header`, `header-first`, `footer`. In the order `header`, `footer`, `header-first` it stays. A foot of the first page alone leaves the head. With both there is no doubt.
- **`-first` and `-left` without the one of all pages show nothing.** An empty one of all pages is enough.
- **`style:display="false"` is ignored.**
- **One without a paragraph** (`<style:header/>`) spoils what comes after it in the kind of page. An empty one needs a `<text:p/>`.
- **A first page of a kind of its own** (`style:next-style-name`) has the head and the foot of that kind, and its `-first` if it has one. Two kinds that name each other take turns, page by page.

**Names twice:** a file whose first page has the foot of all pages said once more, with a recorded change in it, needs other names for that change (`xml:id`, `text:id`, `text:change-id`). With names of their own LibreOffice reads two changes in each of the two. The schema refuses the same `text:id` without an `xml:id`.

**Met in 362 files:**

- **53 have words or fields in heads or feet.** None has one of the first page or of even pages. In 6 a kind of page names another one after it. 15 begin with another page number than 1.
- **What is in them:** 48 page numbers, 19 counts of pages, tabs, dates, 9 pictures, 4 lists, 4 comments, 3 links and one text box. 8 heads have a `text:tracked-changes` of their own, 9 a `text:user-field-decls`.
- **Layouts** mostly say `fo:min-height="0cm"` and a space of 0.499 cm.
- **Checked beside LibreOffice:** in 41 files with words there, on the first three pages, 266 of 273 words stand within 6 points of the height they have in its PDF files; the other 7, in four files, are a date that LibreOffice writes anew and words of pages that end elsewhere. The text begins within 3 points of the same height in 22 of 37 files, and within 30 in 35. A title's room above, which `write` leaves out at a page's top, makes most of the difference (11.9 points in 12 files).

**The schema of OpenDocument 1.3 in libxml2** (2.x, through lxml 6.1.3; the file [OpenDocument-v1.3-schema.rng](https://docs.oasis-open.org/office/OpenDocument/v1.3/os/schemas/), 2021-04-27):

- What is foreign to the format (`loext:` and other names) has to be taken out before, and `office:version` set to `1.3`, or no file of LibreOffice is valid.
- It says of `text:page-count` in a `text:span` that it is not expected there, though the schema has it (`paragraph-content`) and it accepts it in a `text:p`. That is an error of the validator: names in a `choice` are lost there. Taking it for a `text:page-number` helps.
- **Two things that LibreOffice writes are not valid:** what was put in and then taken out, as `text:insertion` after `text:deletion` in one `text:changed-region`, and a `text:change-end` between the paragraphs of an item. `write` writes both in the same way, as LibreOffice reads them so.
- Of 1500 random documents 62 have the second (61 of them before heads and feet were written, too), and 1438 are valid but for the first, which 101 have. 49 real files whose text was changed have no error that they did not have before.

## Room between paragraphs and the height of lines

Measured with LibreOffice 24.2.7 on small files of Liberation Serif at 12 points, whose PDF files were read by `pdftotext -bbox` (2026-12-26 and 27, [258-APP-0355](../issues-done/258-APP-0355-how-each-kind-looks.done), [258-APP-0356](../issues-done/258-APP-0356-styles-of-office-files.done)).

- **In an `.odt` file the room below a paragraph and that above the next one are added:** 20 and 30 points make 50, unless the file's settings say otherwise. With `<config:config-item config:name="AddParaTableSpacing" config:type="boolean">false</config:config-item>` in the set `ooo:configuration-settings` of `settings.xml` it is the larger one, 30. The prefix `ooo` has to be declared (`http://openoffice.org/2004/office`), or the set is not read.
- **In a `.docx` file it is the larger one,** as ECMA-376 asks (17.3.1.33), if the file has a part of settings, an empty one too, whatever `compatibilityMode` it says. They are added if there is no such part, or if it has `w:doNotUseHTMLParagraphAutoSpacing`. Of 1980 real files 55 have no settings and 26 say the latter.
- Pages of `write` have the larger of the two, and the files it makes say so. It does not look at what another program's file says of it.
- **A line of 200 %** is 27.6 points high where one of 100 % has 13.8. The first line of such a paragraph stands as if it were of 100 %.
- **Exactly 30 points** are 30.0. **At least 30 points** are 30.0 too for letters that need less, and what is more than they need is above them.
- **Room, lines and indents of a paragraph alone** (2026-12-27, [258-APP-0358](../issues-done/258-APP-0358-looks-of-single-paragraphs.done)) are in its automatic style. Of 1086 changes of them in 362 files none was lost when the files were read again.
- **No room between paragraphs of one style** (2026-12-31, [000-APP-0385](../issues-done/000-APP-0385-paragraphs-of-one-kind-without-room-between-them.done)) is `style:contextual-spacing="true"`. 175 of 362 files have the attribute, and in all of them it is `false`. The files LibreOffice makes of
  `.docx` files have it where those do. It works as in `.docx` files ([59](59-docx-files-changed-in-place.md)): each of two of one named style leaves out its own room, and automatic styles between them do not matter.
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

**Lists of contents** (2026-12-30, [258-APP-0367](../issues-done/258-APP-0367-lists-of-contents-of-office-files.done)):

- **Rare in this sample:** 8 of 362 files have a `text:table-of-content`, one in each; none has a list of figures or an index. 7 say `text:outline-level="10"`, one 2.
- **How a line is made** is said by a `text:table-of-content-entry-template` for each level (OpenDocument 1.3, part 3, 8.12): the parts of a line one after another. LibreOffice writes the lines by it when the list is made anew, and only then: when a file is opened they are shown as they are in it.
- **Lines made anew by `write`** have the same words as those of the file in 46 of 49. The other three are in `lpod-python_001`, made by an old OpenOffice.org, with no blank behind the number and with numbers that the headings no longer have.
- **LibreOffice 24.2.7 makes the same lines** out of these files, and out of a new list of `write`'s, but for the numbers of the pages. A title of the list that was typed over by hand (`docutils_004`) it replaces by the one in `text:index-title-template`. So a title that is changed has to be changed there too.
- **A number of a heading is counted, not written:** by `text:outline-style`, unless the heading is in a list of another style. `text:is-list-header`, `text:restart-numbering` and `text:start-value` of a `text:h` are what the heading says of itself. If they are lost, all numbers after it are others.
- **Within recorded deletions** a list of contents has no place: `text:deletion` holds paragraphs, so of a list that was taken out only the title's words are there.

**Numbers of captions** (2026-12-30, [258-APP-0372](../issues-done/258-APP-0372-captions-with-numbers.done)):

- **Rare in this sample:** 1 of 362 files has a `text:sequence`, in a frame around the picture and its caption. That is how LibreOffice puts a caption to a picture.
- **The number is in the file, and the count is only said** (`text:formula="ooow:Figure+1"`, part 3, 7.4.13). The prefix `ooow` has to be declared. The names of all series stand in `text:sequence-decls` before the text; what refers to a number names it by its `text:ref-name`.
- **LibreOffice 24.2.7 does not count when it opens a file.** After "Update all" over UNO it counts as `write` does: 121 files of dice, `.odt` and `.docx`, in which each of 134 numbers had been made 17, gave the same numbers but for four. Those stood in the title of a list of contents, which that command replaces by the one of
  the list's template (above).
- **A frame needs its size there.** One file of dice, a table with a picture at the left and one at the right edge in one cell and both without `svg:width` and `svg:height` (the pictures were not to be found), LibreOffice never finished laying out. With sizes it opens at once. `write` has the size of every picture that is there.

## Numbers of headings

2026-12-30, [000-APP-0376](../issues-done/000-APP-0376-numbers-of-headings.done). All that is said of LibreOffice is 24.2.7.2 on Linux, its text export (`--convert-to "txt:Text (encoded):UTF8"`) and its PDF, of some 1100 files made for this. ODF 1.3, part 3, 16.36, 16.37 and 19.500 say less.

- **Test with whole packages.** A flat file (`.fodt`) without `office:master-styles` is finished otherwise when LibreOffice opens it: there a named style with `style:list-style-name=""` still had numbers, and the level was that of the style. Both are not so in a file with master styles, as all files of programs are. Two wrong rules came of that.
- **Files met:** 96 of 362 have headings. Four of these number them by the outline: two with `style:list-level-label-alignment`, two in the older way. One has `loext:num-list-format`. In 21 files the outline gives its levels hanging indents though it shows no number. One file has `text:restart-numbering`.

**Which paragraph has a number of the outline:**

- A style is of the outline if its own `style:list-style-name` is `Outline`; or if it has none and is the first style of the file with that `style:default-outline-level` whose list is none or `Outline`.
- A paragraph whose automatic style says any list, the empty one too, has no number of the outline.
- Else its named style counts. Is that of the outline, `text:h` and `text:p` are both counted. If it says another list or the empty one, neither is.
- If it says nothing: a list said by any style behind it, `Outline` too, means no number. So a style made from Heading 1 has none. If none of them says a list, `text:h` is counted and `text:p` is not.
- The level is `text:outline-level` of the `text:h`; of a `text:p` it is that of its style.
- `text:is-list-header="true"` is not counted, and does not begin the levels below anew. A heading in a table's cell counts, and so does an empty one.
- A heading in a `text:list` has the number of its item. LibreOffice writes headings so whose style is of another list than the outline.

**What the number is:**

- A level that no heading has had yet counts as its first number, and stays so: `1.1`, `1.2`, then a heading of level 1 is `2.`.
- `style:num-format=""` counts, and shows prefix and suffix alone. In the levels below its number goes with what stands behind it up to the next number.
- `loext:num-list-format` comes before prefix, suffix and `text:display-levels`. A level named twice in it is replaced once: `%2%x%2%.%1%` gives `1x%2%.1`.
- `loext:is-legal="true"` makes common figures of all numbers in the text of this level, but for those with a zero before them, which stay.
- After Z come `AA, AB`, and with `style:num-letter-sync="true"` `AA, BB`. After the 29th Russian letter come `Аа, Аб`.
- Names of `style:num-format` that ODF does not have: `01, 02, 03, ...`; `А, Б, .., Аа, Аб, ... (ru)` and the same in small letters; `1st`; `First`; `One`; `*, †, ‡, §, **, ††, ...`. Word's numbers between dashes become `1`.

**Where the lines stand** (`fo:margin-left` and `fo:text-indent` of the level):

- For a style that is of the outline they come before what the styles behind it say, but not before what it says itself or the paragraph's automatic style does. For a heading whose styles say no list they come before all but the automatic style. A paragraph without a number has none of them.
- They hold where the level shows no number too. LibreOffice writes `style:list-style-name=""` into the styles of headings for that case, so that they do not.
- In the older way (`text:space-before`, `text:min-label-width`) both are added to what the styles say, and the first line is set out by the width.
- A level without properties has nothing between the number and the words.

**How far `write` agrees:** of 1211 headings in 147 files (from the 362, and from 55 that LibreOffice made of `.docx` files with numbered headings) 1083 have the same number in LibreOffice's text. Of the others nearly all are items of a list, and the rest begin anew, are in recorded changes, or have figures as `One`. In 170 files with other rules written by `write`, 1788 headings have LibreOffice's numbers, and 145 differ for the same reasons.

## Lines, grounds and heights of tables

2026-12-30, [000-APP-0378](../issues-done/000-APP-0378-lines-and-grounds-of-tables.done). OpenDocument 1.3, part 3, 17.18 (cells) and 17.17 (rows). From the 362 files.

- **All of it is in the automatic styles of the cells.** None of the files names a style for cells without one (`table:default-cell-style-name`), has cell styles with names of their own, or says how a double line is parted (`style:border-line-width`). One table has a ground of its own.
- **Lines** are `none` or `solid` with a width in points, centimetres or inches. **Heights** are `style:min-row-height` in 38 styles of rows and `style:row-height` in 5.
- **28 files say the widths of columns only as parts** (`style:rel-column-width="26962*"`), 42 tables, 13 of which say no width of the table either. LibreOffice lays them out by those parts, over the whole text if the table says no width.
- **LibreOffice 24.2.7.2** shows nine files with many such tables as `write` does. The sides that two cells share are said by both in the files it writes.
- **`style:use-window-font-color="true"` in the default style of paragraphs** is what makes words without a colour white on a dark ground in LibreOffice. Without it they are black there, as `write`'s own files showed. LibreOffice takes some grounds of middling brightness for dark (`#00c864`), on which `write` leaves words black.
- **Written by `write`:** a sample with every kind of line, ground, height and place of words, written as `.odt` and as `.docx`, looks the same in LibreOffice's PDF of both and in `write`'s own.

## Lines and grounds of paragraphs

2026-12-30, [000-APP-0380](../issues-done/000-APP-0380-lines-and-grounds-of-paragraphs.done). From the 362 files, and one that LibreOffice 24.2.7.2 made of a `.docx` with frames of every kind.

- **They are rare:** in one file paragraphs have lines, in 6 a ground.
- **The lines stand within the margins** of the paragraph, and its words farther in by the padding and the line. **`InvertBorderSpacing`** in `settings.xml` turns that round: the lines stand outside of the margins, as in Word. LibreOffice writes `true` when the text came from a `.docx`; of the 362 files 190 say `false`, none `true`.
- **LibreOffice says of a frame** the width (`fo:border="0.99pt solid #c00000"` for one of 1 pt), the padding of each side (0 where no line is) and `style:shadow="none"`; for a double line `style:border-line-width` with its two lines and the room between them. Paragraphs that Word parts by `w:between` get `style:join-border="false"`.
- **Written by `write`:** the sample as `.odt` has the same frames in LibreOffice's PDF as in `write`'s own.

## References in the text

2026-12-30, [000-APP-0377](../issues-done/000-APP-0377-references-in-the-text.done). OpenDocument 1.3, part 3, 7.7.5 (`text:reference-ref`), 7.7.6 (`text:bookmark-ref`), 7.7.8 (`text:sequence-ref`).

- **Files met** (all 362): 4015 `text:bookmark-ref` with `text`, 4013 of them in one file, a program's reference manual; one `bookmark-ref` and one `reference-ref` with `page`; one `text:note-ref`. No `text:sequence-ref`. All but the last say what `write` can say too.
- **What LibreOffice 24.2.7.2 says** ("Update all", then its text; the levels of the headings are `Chapter %1.`, `%1.%2.`, `(%3)`):

| `text:reference-format` | `bookmark-ref` on a heading of level 1, 2, 3 | `sequence-ref` on a caption `Figure 1. A bridge` |
|---|---|---|
| `text` | its words | `Figure 1. A bridge` |
| `page`, or none | the page | the page |
| `direction` | `above` or `below` | the same |
| `number`, `number-no-superior` | `Chapter 1`, `1.1`, `(a)`: without the point at the end | nothing |
| `number-all-superior` | `Chapter 1`, `1.1`, `1.1.(a)` | nothing |
| `category-and-value` | not tried | `Figure 1` |
| `value` | not tried | `1` |
| `caption` | not tried | `A bridge`: without what parts it from the number |

- A `bookmark-ref` to a bookmark in a caption says nothing for the three forms of `number`, and the page for the last three. So a number of a caption is referred to by `text:sequence-ref` alone.
- **A place that is not there** gives `Error: Reference source not found`.
- **Checked:** 91 of the files were given references to up to four headings or captions by `write`, with another word at the first of them. In LibreOffice with all fields updated all 91 have the same text as in `write`.
- **A trap for checks with libxml2:** its RELAX NG refuses `text:bookmark-ref`, `text:reference-ref` and `text:page-count` within a `text:span`, and in some paragraphs outside of one, though the schema allows them. The schema gives such elements as a choice of names for one pattern. With `text:page-number` without attributes in their place, only for the check, the same files are valid.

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
