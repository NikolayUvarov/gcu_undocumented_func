# OpenDocument texts in `write`

Design page of `.odt` files in the document editor ([258](../../issues-done/258-wysiwyg-document-editor.done)), written with
[258-APP-0341](../../issues-done/258-APP-0341-opendocument-texts-both-ways.done). It says how a file of another program's is read,
changed and saved without spoiling it, and what `write` does with what it does not know. What is said here is what `write/src/odt`
does and `tests/write_odt_host.rs` checks on the host. How the program is used is in [docs/tools](../tools/README.md),
section 4.23; how a document is held in memory is in [format.md](format.md), section 3.

The format is [OpenDocument 1.3](https://docs.oasis-open.org/office/OpenDocument/v1.3/) (ISO/IEC 26300 is its version 1.2): a ZIP
archive with the text in `content.xml`, the styles that have names in `styles.xml`, pictures and the rest beside them.

## 1. What somebody else wrote stays

An `.odt` file says far more than `write` can show. So the file is not turned into a document and back:

- **Every block of the text is known with the bytes it takes** (a paragraph, a list, a table, a section's beginning). A block whose
  paragraphs were not changed is written as those bytes. A text that nobody changed is written as a whole as it was, and so is `styles.xml`.
  In a part that is changed the spaces of names get their usual names, if a program gave them others (`ns0:p` for `text:p`).
- **A paragraph that was changed keeps its style's name.** If it got a look the style does not have, a new style is made: a copy of
  the old one with that one thing changed.
- **All other parts of the archive stay as they are:** `styles.xml` with at most the named styles that were needed added to it, those
  changed whose look was chosen anew, and the heads and feet of pages that were changed; settings, pictures, objects, scripts.
- **What would no longer be true goes:** the picture of the first page, signatures, the counts of words and pages. `meta.xml` gets
  the date and the program's name.

**What `write` does not edit is kept as a thing in the text:** a field, a frame other than the text boxes below, a formula, a list of figures, a list of contents that is more than those below. It holds the file's own words of XML and is shown as grey words. It is moved, copied and deleted as one
character, or as one paragraph where it stands between paragraphs, like the two ends of a section.

## 2. What a document is there

| In `write` | In the file |
|---|---|
| a title, headings, text, a quote, a program's text | `text:p` and `text:h` with the styles `Title`, `Heading 1`…, `Text body`, `Quotations`, `Preformatted Text`, or any whose parent is one of them |
| a program's text of several lines | one paragraph for each line, as LibreOffice's own style is meant |
| a rule | an empty paragraph of the style `Horizontal Line` |
| a page's beginning | `fo:break-before="page"` in the paragraph's style; `auto` in a paragraph whose kind begins pages and which itself does not |
| strong, slanted, struck, underlined, raised, lowered, in capitals, colours | `text:span` with an automatic style; capitals are `fo:text-transform="uppercase"` and small ones `fo:font-variant="small-caps"` (000-APP-0410), of which one takes the place of the other. Those that the style of a kind of paragraphs says are the kind's, and so is its underlining (000-APP-0412) |
| code in a line | a span in the style `Source Text`, or in a font whose letters are all of one width |
| a list with boxes | items that begin with ☐ or ☒, which is how Pandoc writes them; ☑ is read too |
| a loose list | room below its paragraphs |
| a list that goes on at an inner level | the outer lists around it have an item with nothing but the inner list, as LibreOffice writes them |
| a table's head | `table:table-header-rows` |
| a link's title | `office:name`: LibreOffice keeps no other |
| a picture | `draw:frame` in the line, with its width and height, around a `draw:image` that leads to `Pictures/` (section 3) |
| a picture at an edge of the text | the same frame at `text:anchor-type="char"`, with a style of its own (`WFrame1`): `style:wrap="parallel"`, `style:horizontal-pos` `left` or `right`, at the paragraph's top, 0.125 inch from the words |
| a picture at a place of its own | the same with `style:horizontal-pos="from-left"` and `svg:x`, `style:vertical-pos="from-top"` and `svg:y`, from the paragraph or the `page`; `style:wrap` `parallel`, `left`, `right`, `none`, or `run-through` with `style:run-through` `foreground` or `background` |
| a text box | `draw:frame` at `text:anchor-type="char"`, with a `draw:text-box` in it and a style of its own that is made from the style `Frame` (below) |
| a list of contents | `text:table-of-content`, with its title in `text:index-title` and a `text:p` for each heading after it |
| a caption | the style `Caption` |
| a number that counts its series | `text:sequence` with its name, `text:formula="ooow:Figure+1"` and the number; the name is in `text:sequence-decls` too |
| a reference | `text:bookmark-ref` to a bookmark around a heading, or `text:sequence-ref` to the number of a caption; `text:reference-format` is `number-no-superior`, `text` or `page`, of a caption also `category-and-value`, `value` or `caption` |
| a comment | `office:annotation` with a name, and `office:annotation-end` with the same one after the words; without an end it is on the place |
| an answer | an annotation with `loext:parent-name`, on the same words |
| a settled comment | `loext:resolved="true"` |
| words that were put in | `text:change-start` and `text:change-end` around them, and a `text:changed-region` in `text:tracked-changes` with who and when |
| words that were taken out | `text:change` where they were; they themselves stand in the region, with the ends of paragraphs among them |

The two attributes of `loext` are LibreOffice's own. A comment's bytes stay unless it was changed (258-APP-0346).

**Text boxes** (000-APP-0383, `write/src/odt/boxes.rs`).

- **Which are read:** a frame with one `draw:text-box` that has a paragraph in it at least, anchored to a paragraph or a letter. Kept as things are those in the line of words, at a page, in groups, turned, whose words go on in another one (`draw:chain-next-name`), and those in notes, in other boxes, in heads and in feet.
  So a picture with its caption, as LibreOffice makes one, is a box with a picture in it, and its number is counted.
- **How one looks** its style says, and those that this is made from: the lines and the room as those of a cell, `draw:fill` or the older `fo:background-color`, both with how much is seen through them, and `draw:textarea-vertical-align`. Its height is `fo:min-height`, or `svg:height` where that is not said.
  Its width is `svg:width`. One of less than 5 mm was never laid out: then it is `style:rel-width` of the text's width.
- **Nobody having changed it,** the file keeps the frame as it is, and so when its words change. When its look changes, its style gets what is new.
- **LibreOffice takes a frame whose style is made from no other one for a drawing.** That has no tables and other lines. If such a one gets a table or another look, it becomes a frame.
- **Told before a save** are only marks: those of notes in a box, which then stand beside it, and a second mark of one box. A frame has all the rest.

**Numbers of captions** (258-APP-0372) follow the rules of those in `.docx` files ([docx.md](docx.md), section 2). A series is counted here if each of its numbers adds one to the one before it, is written in usual digits and stands in the text or in a text box, not in a frame that is kept.
A number keeps the name it is referred to by (`text:ref-name`).

**References** (000-APP-0377) follow the rules of those in `.docx` files ([docx.md](docx.md), section 2). `text:bookmark-ref`, `text:reference-ref` (to a mark that LibreOffice calls a reference) and `text:sequence-ref` are read.

- `number` and `number-all-superior` are read where the number names all levels above it, `number-no-superior` for any heading that is counted here.
- `direction`, `chapter`, references to notes (`text:note-ref`), and `number` and its like of a caption, of which LibreOffice makes nothing, stay fields.
- A caption whose number has no name yet gets one (`refFigure0`), as LibreOffice does it.

**Numbers of headings** (000-APP-0376). The file says them once, in `text:outline-style`, with a level for each. `write` reads these as the rules that a document has for its levels ([format.md](format.md), section 2).

- **What is read of a level:** its text (`style:num-prefix`, `style:num-suffix` and `text:display-levels`, or LibreOffice's `loext:num-list-format`, which comes first), figures, beginning, what stands behind the number, and its indents. LibreOffice's names for figures that ODF has none for are known: `01, 02, 03, ...`, `А, Б, .., Аа, Аб, ... (ru)`, `1st`, `*, †, ‡, §, **, ††, ...`.
- **Which headings have a number** is what LibreOffice makes of the styles: one whose style says `style:list-style-name=""` or names another list has none, nor one whose style is made from another that is of a list. `text:is-list-header` takes it from a single heading.
- **What no rule can say is not shown, and stays in the file:** a heading that begins its level anew (`text:restart-numbering`), numbers of two sorts in one text (`loext:is-legal` over levels with other figures), figures such as `One` and `First`. So does the look of the number itself.
- **A heading in a list** (`text:list`) is an item of it, with the number of that list.
- **With other rules** the outline is written anew. Styles of headings that said they are of no list are given the outline then, and a heading that is to have no number says so in a style of its own. All headings stand where they stood.
- **ODF has no words for two things:** a count that goes on over the levels above, and a level named twice in one text. `write` says at the save that these are not kept.
- After the 29th letter LibreOffice writes Russian numbers `Аа, Аб`, and `write` `АА, ББ`, as in `.docx` files.

**Lists of contents** (258-APP-0367) follow the rules of those in `.docx` files ([docx.md](docx.md), section 2): the lines are the file's own while its headings, its paper and the list's depth are as they were read, and else all are made anew, with the pages `write` lays the text out on.

- **Which ones are lists here:** those that are made of the headings of the whole text by their levels. One of a chapter, of other styles (`text:use-index-source-styles`) or of marks in the text stays a thing shown as grey words, and so does one with changes, comments, notes or pictures in its lines.
- **A line is made as the list says** (`text:table-of-content-entry-template`): the link, the number of the heading, its words, words that stand in every line, the tab with what leads to it, and the page, in this order or any other, with the styles named there. Its paragraph has the style of the lines the list had on that level.
- **The numbers of the headings** in the lines are worked out as LibreOffice does it: by `text:outline-style`, or by the list a heading is in.
- What a heading says of its number (`text:restart-numbering`, `text:start-value`) stays with it when it is changed, as long as the file's outline is.
- **A new list** gets the styles `Contents Heading` and `Contents 1`…`Contents 6`, if the file has none, and leads to bookmarks at the headings.

**Items that are there for the level alone** (258-APP-0349). An item that begins with a list has no sign in LibreOffice and is not
counted, so `write` does not show it either: what is in it belongs to the item before it, or stands in the inner list alone.

- The inner list goes on with the numbers of its level, unless an item of a higher level came between.
- What the outer lists say stays with the inner one, and they are written around it again. All inner lists of a file may keep 4 MiB
  of that; beyond it such an item is shown like any other, or its next lists are written without the outer ones.
- An item of another file's text that begins with a list gets an empty paragraph before it, or its sign would be lost.
- Within what was taken out, and in a list that something was taken out of, such an item is still shown with a sign of its own.

**Changes that were recorded** (258-APP-0347). An `.odt` file has what was taken out beside its text, other files have it in the text.
`write` shows it in its place, so it is put there when the file is read and folded up again when it is written:

- Paragraphs that were taken out have their own styles in the region. The one in the text has the style of the first of them if words
  of it are left before the mark, else that of the last.
- A list that stands partly in a region is tied to its parts by names (`xml:id`, `text:continue-list`), so that its numbers go on.
- A region stays as it was as long as nothing in it is changed or settled. A date is needed in each: one without is written as
  1970-01-01T00:00:00 and read as none.
- **Told before a save, as an `.odt` file has no place for it:** changes of the ends of cells and of whole rows, ends of paragraphs that
  were taken out before a table, contents or a program's text, and items of lists that go on after such an end. That words were
  moved is not kept.
- Changes of looks (`text:format-change`) are kept as they are and are not shown. They go when all changes are accepted.
- **Whether changes are recorded** (258-APP-0348) is `text:track-changes` of `text:tracked-changes`. Where that element has no such
  attribute they are recorded, as in LibreOffice; where there is no element they are not. A text without changes that is to record
  them gets the element with nothing in it.

**How the kinds of paragraphs look** (258-APP-0356) is read from the file's named styles and written into them by the rules of `.docx` files
([docx.md](docx.md), section 2). What differs:

- Below a style and its parents are the defaults of `style:default-style`, and below these a serif font at 12 points.
- A font's sort is in `style:font-face` (`style:font-family-generic`, `style:font-pitch`), if its name does not tell it.
- Sizes, room and lines may be parts of the parent's (`fo:font-size="120%"`), which are counted out.
- A program's text is a paragraph for each line here, and no style says what room is around all of it. `write` tells before a save that another
  room than a new document's is not kept.
- The styles a document has for itself (`style:automatic-styles`) belong to single paragraphs: they are not looked at and not changed.
- **Room between two paragraphs** is added up by LibreOffice in `.odt` files, unless their settings say `AddParaTableSpacing` is `false`. A new
  file says it, as `write` takes the larger one. The setting of another program's file stays, and is not looked at.

**Letters and sizes of words** (258-APP-0357) are read from the automatic styles of their spans, of the paragraph around them and of characters, and
written into those of the spans by the rules of `.docx` files. What differs:

- A size may be any; one that is a part of the size around it (`fo:font-size="80%"`) is not looked at.
- A font is named by its family (`fo:font-family`), so that no list of fonts has to have it.
- How far apart letters are (000-APP-0422) is `fo:letter-spacing`, a length or `normal`; a part of something (`10%`) is not looked at.

**Room, lines and indents of single paragraphs** (258-APP-0358) are read by the rules of `.docx` files too, from the automatic style a paragraph has and from a
named style that is not the one of its kind. What differs:

- **Written** they are in a new automatic style (`WP1`) that has all the old one said and is based on the same named style. The other paragraphs of the old one keep it.
- A paragraph in a cell may say where its lines stand; what stands deeper in a cell does not take that from it, so it is said of each.
- **No room between two of one kind** (000-APP-0385) is `style:contextual-spacing`, between two paragraphs with the same named style, by the rules of [docx.md](docx.md) otherwise.
- Where recorded changes took paragraphs out, how one stands is decided by the paragraph as it is shown, not by the parts the file has of it.

**Lines around single paragraphs and the ground behind them** (000-APP-0380) are `fo:border…`, `fo:padding…` and `fo:background-color` of a paragraph's style, read as those of a cell. What differs from `.docx`:

- **The lines stand within the margins** (`fo:margin-left`, `fo:margin-right`), and the words farther in by the line and its padding. So the indent here is the margin, the padding and the line together, and it is taken apart again when it is written.
  With `InvertBorderSpacing` in the settings, which LibreOffice sets in a file that was made from a `.docx`, they stand outside of the margins, as in Word.
- **Written** they are in the new automatic style of the paragraph, in millimetres and points.
- **Not looked at,** and kept: `style:join-border="false"`, which gives each paragraph a frame of its own, and shadows.

**Tab stops** (258-APP-0361) are `style:tab-stops` of a paragraph's style, and `style:tab-stop-distance` of the style that all of them have in common:

- **A style that has a list of stops has just those,** and an empty list means none. One without a list has those of the style it is based on.
- **They are counted from the left indent,** unless the settings of the file say otherwise (`TabsRelativeToIndent` is `false`). Here they are counted from where the text begins, so the indent is added, and taken off again.
- **Numbers** are aligned by `style:type="char"` with the sign that `style:char` names. `write` reads any sign as "the point of the number" and writes a comma or a point, whichever more numbers at such stops of the document have.
- **What leads there** is read from `style:leader-text`, or from `style:leader-style` without it: dots, dashes, a line, or a point in the middle. Another sign is a line here.
- **Written** they are in the automatic style that a paragraph gets for its own looks.
- In paragraphs with an indent, LibreOffice counts the distance after the last stop from that indent, and `write` from the edge of the text, as Word does. So such words may stand elsewhere on the pages here than there.

**The widths of a table's columns, and where it stands** (258-APP-0359) are in the styles of the table and of its columns:

- **Each column** has `style:column-width`. If the table is as wide as the text (`table:align="margins"`, or none, with no room beside it) or says a part of it
  (`style:rel-width`), the columns are parts of that; else they are as long as they say. If one says no width, or all are to be as their words
  need (`style:use-optimal-column-width`), they are so here.
- **Where it stands** is `table:align` (`center`, `right`, else the left) and `fo:margin-left`.
- **Written:** the table gets a new automatic style with all the old one said besides, and each column one. The widths are said in millimetres always, since
  LibreOffice needs them so, and `style:rel-width` beside them for parts. A table nobody spread out otherwise keeps its bytes.
- `style:rel-column-width` counts only where columns say nothing else: they are those parts of the table's width, or of the text's if the table says none. Of the files at hand 28 have such tables, 42 in all; 262 other tables say both, and the two agree.

**How the cells of a table look** (000-APP-0378) is in the styles of the cells, the rows and the table:

- **The style of a cell** is its own, else the one its row or its column names for cells without (`table:default-cell-style-name`). It says the lines (`fo:border`, `fo:border-top`…), the ground (`fo:background-color`), where the words
  stand (`style:vertical-align`) and the room around them (`fo:padding`…). What it does not say is not there: no line, no room.
- **A cell without a ground** shows that of its row, and a row without one the table's.
- **Lines** are read in all words and units that XSL-FO has. A double line is as thick as `style:border-line-width` says of its two, else a third of the whole.
- **The height of a row** is `style:min-row-height`, the least, or `style:row-height`.
- **Written:** a cell that was changed gets a new automatic style with all the old one said besides; the sides that stay keep their words. The other cells keep the style they had. Between two cells both say the line, as LibreOffice writes it.
- **A cell that is to have no ground** in a row or a table with one gets a white one, for nothing else hides it.

**The paper** (258-APP-0354) is that of the kind of pages (`style:master-page`) that the first paragraph is on, by its style or as `Standard`:
the size and the margins of its `style:page-layout` in `styles.xml`. A first page of a kind that another one follows (`style:next-style-name`)
is passed over, for the text goes on on the other.

- **A paragraph or a table whose style asks for a kind of pages** (`style:master-page-name`) begins a page here, and a part with a paper of its own if that kind's is another one (000-APP-0384).
- **A part made here** is on a kind of pages with that paper that the text asks for already, or on a new one: `Wmp1` with the layout `Wpl1`, a copy of the kind most of the text is on, heads and feet included. A made one that no style asks for any more goes.

- **A head or a foot takes room from the text:** it stands within the margins of the file, and the text begins below it. In `write` the margin goes up to the text, so it is the
  file's margin and the room of the head together, and how far the head is from the edge is the file's margin.
- **Another paper** is written into the layouts that had the old one, and into those of the other kinds of pages the text has if they had the same margins. If the file has no layout, the list before the save says so.
- `write` keeps 0.1 mm. A size or a margin that is the same after that keeps the file's own words, as `8.2701in`.

**Heads and feet of pages** (258-APP-0364) are in the kinds of pages in `styles.xml` (`style:header` and `style:footer` of `style:master-page`), with automatic styles of that part, which have nothing to do with those of the text:

- **Shown** are those of the kind of pages that most of the text is on, as above for the paper: `style:header`, and for the first page and even ones `style:header-first` (also `loext:header-first`, LibreOffice's name for it
  in files of version 1.2) and `style:header-left`. If the first page is of another kind that goes over to that one, its head and foot are the first page's. If two kinds follow each other in turns, as left and right pages do, those of
  the left ones are the even pages'.
- **Which count:** one of the first page or of even pages is seen only beside one of all pages, as in LibreOffice, whatever `style:display` says. If the other kind of page has none where all pages have one, that place is empty, and is so in `write`.
- **What other kinds of pages have beside** is told in the line below the page when the file is opened, and stays in the file.
- **The page's number and how many there are** are `text:page-number` and `text:page-count`. A first page that does not begin with 1 (`style:page-number`), and other digits, stay so in the file; `write` shows the page's place in plain
  digits, and says so when it opens the file. As with `.docx` files no page has a number that is not in the file ([docx.md](docx.md), section 2).
- **Where the text begins.** A layout says how high the room of a head is (`fo:min-height`, with the space between it and the text in it) and how wide that space is. Words that need more push the text on, unless the layout says a fixed
  height (`svg:height`). With `style:dynamic-spacing` they take the space first.
- **What is changed goes into `styles.xml`:** the blocks that were not changed keep their bytes there, and so does all else of that part. New automatic styles of words in a head stand there as well; names that both parts have are not
  mixed up.
- **A new head** gets a room in the layout that is as high as the margin leaves it, with `style:dynamic-spacing`, so that the text in LibreOffice begins where it does here. Kinds of pages
  that had one layout and are to have different ones now are parted: the first of them keeps it, and the others get a copy (`Wpm1`).
- **LibreOffice shows no foot on a first page that has a head of its own and no foot of its own.** Where all pages have one, `write` says it once more for the first page. The same goes for a kind of page that has nothing of what all pages
  have. A head that all pages lack gets an empty one of all, or that of the first page would not be seen. When such a file is opened again, these are heads and feet of their own.
- **One that was taken off** is gone from the file, with its words.
- **Told before a save** into the file it was opened from: how far a head or a foot is from the edge, if that was changed and there is none, as the file has no place for it. Comments and changes that were recorded stay in heads as they do in the text;
  one that is said once more has no comments, and names of its own for its changes.
- **Not shown:** text boxes and other frames in them, which are things that stay, and the lines and grounds that a layout gives a head.
- If the names of styles in a file have signs that are not letters of any language (U+FDD0) or a zero byte, its heads and feet are left alone, and it is told that there are some.

## 3. Pictures

What a document shows goes into its file (258-APP-0350, `write/src/pictures.rs`), for `.odt` files and for `.docx` files alike:

- **Which:** those that are found beside the document, and those inside the file it came from when it is saved as the other kind. A
  picture goes in once, however often it is shown.
- **What it is, its first bytes say,** not its name: PNG, JPEG, GIF, BMP, TIFF, WMF, EMF; SVG in `.odt` only, as `.docx`
  files have no place for it alone. A WebP goes into a `.docx` as a kind that is shown everywhere (000-APP-0394): its first picture as
  a JPEG of quality 95 if it is a photo that nothing is clear in, or else as a PNG with every dot as it was.
- **Its name there** is that of its file in letters of ASCII, `picture` if none are left, with a number after it if there is one of
  that name.
- **How large it is shown:** the part of the text's width that the document says, or as many dots as it has at 96 an inch, and no
  wider than the text.
- **On the pages and in a PDF** are JPEG, PNG, GIF, WebP, BMP, EMF and WMF pictures; of a moving one the first (000-APP-0387, 000-APP-0391, 000-APP-0414). The
  others are their words there, and stay in the files.
- **How large a file shows it** (258-APP-0352) is what the document has when it is opened: `style:rel-width`, else `svg:width`, or in
  a `.docx` file `wp:extent`, else the width in the style of a shape of the older kind. It becomes whole hundredths of the text's
  width, 100 for one that is wider. If that is the size its dots give, within half a hundredth, the document says no width. The first
  512 KiB of a picture tell its size; if they do not, it has its width in hundredths.
- **A picture whose width is not changed** keeps its frame as the file has it. Another width changes both sides, in the relation they
  have in the file, and leaves the rest of the frame.
- **Stretched, cut, mirrored and turned** (000-APP-0386): both sides count, and what is cut, mirrored and turned as well. A height within half a hundredth of what the width gives, or within a dot of it, is its own.
  - In an `.odt` file these are `svg:height`, `fo:clip`, `style:mirror` and `draw:transform`. `fo:clip` has lengths of the picture's own size, which its file tells: its dots by the dots an inch that a PNG (`pHYs`) or a JPEG (JFIF) says, else 96. A `skewX` is not looked at.
  - In a `.docx` file they are `a:ext`, `a:srcRect`, and `flipH`, `flipV` and `rot` of `a:xfrm`; in a shape of the older kind `croptop` and its like, `flip` and `rotation`.
  - Upside down is mirrored and turned by 180°.
  - Another height, cut or turn is written into the frame that is there, and the rest of it stays: its outline, its line, its name.
- **Where it stands** (258-APP-0371, 000-APP-0381) is what the file says of a picture that is not in the line: so far across from the text, its margins or the sheet, or by a word (`left`, `center`, `right`), and so far down from the paragraph, the line, the margins or the sheet. Here it becomes a
  distance from the text's left edge and one from the paragraph or the sheet's upper edge ([pages.md](pages.md), section 4). At 0 from the text's left edge it is at the left; where it ends at the right one, at the right.
  - What is around it: `parallel`, `dynamic`, `biggest`, `wrapSquare`, `wrapTight`, `wrapThrough` and `w10:wrap` of the older kind put the words beside its box, not along its outline; `left`, `right` and `largest` at one side; `none` and `wrapTopAndBottom` at none. `run-through` and `wrapNone` are over the words, or behind them with
    `background` and `behindDoc`.
  - Pictures in heads and feet are shown as well, those behind the whole page too.
  - Nobody having moved it, the file keeps it as it is, with its height and its outline for the words. Moved, it is written as one of ours; its size, its words and what was done to the picture stay. A shape of the older kind is made anew.
  - Its width in an `.odt` file is in inches alone: `style:rel-width` of a frame that is not in the line is not of the text's width.
- **When the paper becomes another one** (258-APP-0354) it keeps its part of the text's width, so it grows or shrinks with the text. One that
  says no width stays as large as its dots make it. Word and LibreOffice leave its size as it is.
- **In a file of the other kind** it has the same part of the text's width. It is cut, stretched, mirrored and turned there too.
- **A photo whose camera was held otherwise** is decoded, turned and packed again (JPEG, quality 95): LibreOffice does not look at
  that note of a camera in a document.
- **What stays an address:** a picture on the net, one that is not found, one of more than 32 MiB, or one that would make the file
  larger than 48 MiB. So does a link that the file had already: what nobody changed stays as it was.
- **The document has them from then on:** saved again, it takes the same bytes, also if the file beside it is gone. It holds 64 MiB
  of them at most. What was not saved is kept with their names in the file, so they are found after a crash.
- **A web page** gets the pictures that are inside the document's file as `data:` addresses, up to 64 MiB. An EMF
  or a WMF goes there as a PNG of what it draws (000-APP-0415). A TIFF, which browsers do not show, is told of, and its words stay. Pictures beside a document are addresses in its web page.
- **A Markdown text** gets the pictures that only the document has as files in `NAME-pictures/` beside it (258-APP-0351), written
  before the text. A file that is there already stays: if it is the same picture, the text leads to it, else the new one gets the
  next number. One of no known kind, or beyond 64 MiB of them all, is told of before the save.
- **What is copied into another document** takes its pictures along when that one is opened: those inside the first file with their
  bytes and under an address that nothing else has there, those beside it by the way that leads to them from the other directory.

## 4. Saving

1. The document is made to fit the file: what an `.odt` file cannot say is changed into the nearest thing it can, and counted.
   This is what "X has no place for" lists before a save (MC-11.5).
2. Its blocks are written: the untouched ones as bytes, the others anew.
3. **What was written is read again and compared** with what was meant. If a block differs, it is written once more with less of the
   file's own: first anew with its styles, then with styles that say everything themselves. If a paragraph still differs, the
   program goes to it and asks.
4. The parts are packed, the pictures among them, which `META-INF/manifest.xml` names. `mimetype` comes first and is not packed, as the format asks.

Before that, `write` asks for the memory all this takes at once. If there is none, it says so and does not begin: a program that runs
out of memory ends, and the document with it.

**What an `.odt` file has no place for:** the language of a program's text, blocks and tags of HTML, a Markdown file's own first
lines, a second mark of one note, a note that nothing points to.

**What Markdown has no place for,** when such a document is saved there: everything of section 1 that is kept as a thing, and styles that
no kind of paragraphs has.

## 5. Reading apart

The file is somebody else's, so a worker reads it (MC-11.11): a copy of `write` with the file's bytes, read only, and nothing else.
It opens the archive, reads the XML and answers with a document in bytes (`write/src/wire.rs`).

`write` takes the answer for data from outside. It checks every number, range, depth and reference in it, so that no answer gives
a document that breaks a bound of the program: blocks follow one another, paragraphs point at blocks that are there, a list, cell or
note stands in one place, a table has all of its cells.

**Bounds:** a file of 48 MiB, 32 MiB for one part unpacked, 32 MiB for the document in memory, 128 containers in one another,
200 000 cells in a table.

**What is refused by its name:** a file with a password, a workbook (which `calc` opens), other kinds of OpenDocument files, an
archive whose names lead out of it or stand twice, a file that ends early.
