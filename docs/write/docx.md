# Word's texts, `.docx`, in `write`

Design page of `.docx` files in the document editor ([258](../../issues-done/258-wysiwyg-document-editor.done)), written with
[258-APP-0342](../../issues-done/258-APP-0342-word-texts-both-ways.done). What is said here is what `write/src/docx` does and
`tests/write_docx_host.rs` checks on the host. How the program is used is in [docs/tools](../tools/README.md), section 4.23; how a
document is held in memory is in [format.md](format.md), section 3; `.odt` files, which are read and written by the same rules, are in
[odt.md](odt.md).

The format is Office Open XML ([ECMA-376](https://ecma-international.org/publications-and-standards/standards/ecma-376/),
ISO/IEC 29500), its part for texts: a ZIP archive with the text in one part, the styles, the lists' numbers, the footnotes and the
endnotes in others, and lists of relations that say where each part leads to. Both of its forms are read and stay what they are: the
transitional one, which Word writes, and the strict one.

## 1. What somebody else wrote stays

The rules are those of `.odt` files:

- **Every block of the text is known with the bytes it takes,** those of the notes too. A block whose paragraphs were not changed is
  written as those bytes.
- **A paragraph that was changed keeps its style and what it says of itself** (`w:pPr`), and its words what they say of themselves
  (`w:rPr`). Only what has to be different is put in, in the order the schema asks for.
- **All other parts stay as they are:** the styles, with at most the missing ones added and those changed whose look was chosen anew; the lists, with new ones added; pictures,
  settings, themes. Of the heads and feet of pages a part changes only if something in it was changed.
- **What `write` does not edit is kept as a thing in the text.** Drawn shapes, charts and the pictures of objects are drawn on the pages (below). The others, and all of them in the text view, are grey words: fields, frames,
  formulas, controls, breaks of pages and columns within a paragraph, the ends of sections, lists of figures, and lists of contents that are more than those below.

**What goes, whatever was changed:**

- **programs.** A `.docm` or `.dotm` file is opened without them and has to be saved under another name, as `.docx`;
- **signatures** and the picture of the first page, which would no longer be true;
- the counts of words and pages. `docProps/core.xml` gets the date, `docProps/app.xml` the program's name.

## 2. What a document is there

| In `write` | In the file |
|---|---|
| a title, headings, a quote, a program's text | `w:p` with a style named `Title`, `heading 1`…`heading 6`, `Quote`, `HTML Preformatted`, whatever its identifier, or one based on such a style |
| a program's text of several lines | one paragraph with `w:br` between the lines; paragraphs of such a style that follow one another are read as one |
| a rule | an empty paragraph with a line below it |
| a page's beginning | `w:pageBreakBefore`, of the paragraph or of its style; `w:val="0"` in a paragraph whose kind begins pages and which itself does not; a `w:br` of a page within a paragraph is kept as a thing, and becomes a page's beginning in a file of another kind if it stands at the paragraph's beginning or end. The end of a column is that of a page in a file that has no columns. Within a paragraph both are on the pages where they are (000-APP-0418) |
| strong, slanted, struck, underlined, raised, lowered, in capitals, colours | the words' own `w:rPr`; capitals are `w:caps` and small ones `w:smallCaps` (000-APP-0410), of which a word has one: both are all capitals in Word. Those that the style of a kind of paragraphs says are the kind's (000-APP-0412), as its bold and slanted letters and its underlining are; of another style they are the words' own. A colour behind them is `w:highlight` if it is one of its sixteen, else `w:shd`. Letters filled in a way of their own (`w14:textFill`) without a `w:color` are black here, and stay filled until they are given another colour |
| code in a line | the style `HTML Code`, or a font whose letters are all of one width |
| a list | `w:numPr` with a list of the file's or a new one; an item's later paragraphs have its indent and no number |
| a list with boxes | items that begin with ☐ or ☒; ☑ is read too |
| a loose list | `w:contextualSpacing` off, or room below its paragraphs |
| a table's head | `w:tblHeader`; joined cells are `w:gridSpan` and `w:vMerge` |
| a link | `w:hyperlink` with an address or a place; a field `HYPERLINK` is read too. A heading that a link leads to gets a bookmark |
| a link's title | `w:tooltip` |
| a picture | `w:drawing` that leads to a part of the file, in `word/media/`: which ones and how large, as in `.odt` files ([odt.md](odt.md), section 3). One that is not there is a link to its address |
| a picture at an edge of the text | `wp:anchor` with `wp:wrapSquare`: at the paragraph's top, `wp:align` `left` or `right` of the column, 0.125 inch from the words. Which ones are read so is in [odt.md](odt.md), section 3 |
| a picture at a place of its own | `wp:anchor` with `wp:posOffset` from the `column`, and from the `paragraph` or the `page`; `wp:wrapSquare` with the side of the words, `wp:wrapTopAndBottom`, or `wp:wrapNone` with `behindDoc` |
| a picture that is stretched, cut, mirrored or turned | `a:ext`, `a:srcRect`, `flipH` and `rot` of `a:xfrm`, and `wp:effectExtent` for the room a turned one takes beside its sides; the offsets are those of its sides before it is turned |
| a text box | `wp:anchor` with a `wps:wsp`: a rectangle (`rect`, `roundRect`) with its `w:txbxContent`; one of the older kind (`v:shape` or `v:rect` with a `v:textbox`) is read too (below) |
| a note | a footnote; an endnote stays one |
| a list of contents | a field `TOC \o "1-3" \h \z \u`, whose result has a paragraph for each heading, in a control (`w:sdt`) with the title before it |
| a caption | the style named `caption` |
| a number that counts its series | a field `SEQ Figure \* ARABIC` with the number as its result |
| a reference | a field `REF name \h` for words, `REF name \n \h` for a heading's number, `PAGEREF name \h` for a page, with what it says as its result; `name` is a bookmark around what is said |
| a comment | `w:comment` in `comments.xml`, with `w:commentRangeStart`, `w:commentRangeEnd` and `w:commentReference` in the text |
| an answer, a settled comment | `w15:paraIdParent` and `w15:done` in `commentsExtended.xml`, which names a comment by the `w14:paraId` of its last paragraph |
| words that were put in or taken out | `w:ins` and `w:del` around them, one within the other for words that were put in and taken out again; `w:moveTo` and `w:moveFrom` for words that were moved |
| the end of a paragraph that was put in or taken out | the same, empty, in the `w:rPr` of its `w:pPr` |

**Text boxes** (000-APP-0383, `write/src/docx/boxes.rs`).

- **Which are read:** one shape alone at a place of its own, upright, with a paragraph in it at least. Kept as things, and drawn with their words (below), are those in the line of words, in groups, turned, of another outline, with words from top to bottom, with words that go on in another box, and those in notes, in other boxes, in heads and in feet.
- **How one looks:** its line (`a:ln`; double, dashed and dotted ones), its ground (`a:solidFill`; the mean of its colours where it goes from one to another), the room around its words, where they stand, and its height, which is exact, or that of the words with `a:spAutoFit`. What it says by a
  colour or an index of the theme is looked up in `word/theme/`.
- **The colour that its shape has for words** (`a:fontRef`, 000-APP-0409) is that of the words, and of page numbers and references among them, which say none and whose style says none. Written again they do not say it either; black words in such a box say `auto`. In a new shape, or in a file of another kind, they say
  their colour themselves.
- **Nobody having changed it,** the file keeps it as it is, with its shadow and its round corners. When its words change, only these are written, and what the file has for older programs (`mc:Fallback`) goes, since it says the old ones. When its look changes, the shape gets what is new.
  One of the older kind whose look changes becomes one of the newer kind.
- **Told before a save:** lines that are not alike at all sides, as a shape has one line; a least height that is more than the words need, since a shape is as high as its words or as it says; notes in a box, whose marks then stand beside it; a second mark of one box; places of comments in it.

**Drawn shapes** (000-APP-0406, `write/src/docx/figures.rs`): shapes, lines, groups and canvases, which stay in the file byte by byte unless they are taken out.

- **Both ways of drawing are read:** `wps:wsp`, `wpg:wgp`, `wpc:wpc` and `lc:lockedCanvas` with their `a:` parts, and `v:shape` and its kin, `v:group` and lines across the text (`o:hr`). Of `mc:AlternateContent` the newer way is taken, and what is there for older programs if nothing can be drawn of the newer one.
- **What a shape is:**
  - of the 187 names of `a:prstGeom` 129 are known, with their adjustments (`write/src/office/forms.txt`). The others, such as curved arrows, ribbons, scrolls and the buttons of slides, are drawn from what the file has for older programs, where it has that;
  - an outline of its own (`a:custGeom`; `path` and `v:formulas` of a `v:shape` or of its `v:shapetype`).
- **How it looks:** ground and line, what the theme has for them by a number (`wps:style`), dashes, the ends of lines, how much of what is behind is seen; a group's place, turn and mirroring hold for what stands in it.
- **What is only near to it:** a ground that goes from one colour to another, or has a pattern, is one colour, the mean of them.
- **Words in shapes** (000-APP-0407, `write/src/docx/inner.rs`): `w:txbxContent` of both ways, and `a:txBody` of a drawing from another program, are read as a document of their own with the file's styles, numbers and theme. Of the part that they stand in, the text or a head, come their pictures and links.
  - Where they stand: `wps:txbx` with `a:bodyPr`, `v:textbox` with its `inset` and `v-text-anchor`, or the rectangle that the outline has for words (`a:rect`, `textboxrect`).
  - They turn with their shape unless it says `upright="1"`, and those of the older way do not turn; `vert` and `layout-flow` turn them by a quarter. A line that does not break (`wrap="none"`) goes on beyond the shape.
  - The colour that the shape has for its words (`a:fontRef`) is that of words which say none.
- **Pictures in groups and canvases** (`pic:pic`, `a:pic`, `v:imagedata`) are cut, mirrored and turned as they say. A picture that is the ground of a rectangle is drawn in it.
- **What is not drawn, and told:** pictures as grounds of other forms or as tiles, those of the kinds TIFF and SVG, words that go on from one box in another (all of them stand in the first), WordArt, SmartArt. Shadows, glows and the like are not drawn and not told.
- **What the file hides** (000-APP-0417: `hidden` of `wp:docPr`, or of a part of a group; `visibility:hidden` of the older way) is not drawn, takes no room and is not told; the view of lines has a grey word for it. So it is with boxes of words and pictures.
- **A line across the text** (`o:hr`) that is as wide as the text and alone in its paragraph is a rule, as in Markdown; a narrower one is drawn.
- **The turn of a mirrored shape** goes the other way round in the older way of drawing: Word writes a shape turned by 30° and mirrored once as `rotation:-30` there ([knowledge/74](../../knowledge/74-shapes-in-word-files.md)).

**Objects of other programs** (000-APP-0414; `w:object`): a part of a workbook, a formula, a drawing, a file behind an icon, a button or a field of a form (ActiveX). The file has a picture of each (`v:imagedata`), and that is what is drawn, as large as its shape says, or as `w:dxaOrig` and `w:dyaOrig` do.

- **They cannot be opened or changed here,** and nothing in them is run: a press selects one, a key takes it out. The object and its picture stay in the file byte by byte.
- **How far down one stands** in its line is what its run says (`w:position`), as Word has it for formulas; at most as far as it is high.

**EMF and WMF pictures** (000-APP-0414, `libmind/src/metafile/`), in the text, in shapes and of objects. They are lists of what Windows is to draw.

- **What is drawn:** lines, curves and grounds with their pens and brushes, paths, clips, bitmaps with their masks or with dots that are seen through, and words, in the fonts that `write` has, as wide as the file says. A WMF that has an EMF of the same picture within is drawn from that.
- **What is only near to it:** hatches and patterns are one colour, the mean of them; a ground that goes from one colour to another does so in 64 steps.
- **What is not drawn:** records that only the newer way has (EMF+; most such files have the older way too), and signs that no font here has, such as ∀, ⊂ and the pieces of tall brackets. Nothing tells of them yet. A picture of which nothing can be drawn is a grey place on the pages and an empty one in a PDF.
- **A file that asks for too much** is drawn as far as it was read: 192 MiB for what it holds, and so much work for each dot.
- **In a web page** they are PNG pictures, as browsers do not show them (000-APP-0415): about 200 dots an inch, more for a small one, on white, and as wide on the page as in the document. One of which nothing can be drawn is its words there.

**In a web page** shapes, groups, charts and the pictures of objects are PNG pictures (000-APP-0416; [web.md](web.md), section 1).

**Charts** (000-APP-0413, `write/src/docx/charts.rs`, `write/src/office/charts/`): drawn from the numbers, names and formats that the file keeps in the chart's own part, at the size and the place the text has for it. The part, its workbook and its styles stay in the file byte by byte.

- **Which kinds:** columns and lying bars, beside, on each other or as shares of 100 %; lines, areas, pies, rings, points, bubbles, webs, prices of stocks, and several of these at one or two pairs of axes.
- **What belongs to one:** its title and those of the axes, the legend, lines across, ticks, what is said of each number, a table under it, lines from the highest to the lowest and bars between the first and the last; grounds, lines and letters, by the theme and the chart's style (`c:style`) where the file says none; places that the file gives to any of them; and the shapes that were drawn
  over it (`c:userShapes`).
- **An axis that says nothing of its ends and steps** gets them from its numbers, in steps of 1, 2 or 5 with a power of ten, as many as there is room for. The steps may be others than the program had that made the file.
- **Numbers** are written in their format, or that of the axis (ISO/IEC 29500-1, 18.8.31): digits, groups of thousands, percents, powers, dates and times, ways of their own for those below nothing.
- **What is only near to it:** solid kinds are drawn flat, a pie as it is seen from above. How wide words are is reckoned with the letters of `write`, so that lines of a long name or a legend may break elsewhere.
- **What is not drawn, and told** as "charts": surfaces, trend lines, ranges of error, the second pie beside a pie, and pictures as grounds.
- **They cannot be changed here,** nor their numbers: a press selects one, a key takes it out. The workbook in the file is not read, so numbers that were changed in it alone are not seen.

**Numbers of captions** (258-APP-0372). A field `SEQ` with a name, and with nothing but `\* ARABIC`, `\* MERGEFORMAT` or `\n`, is a number of its series here.

- **They are counted anew,** as Word does it when a file's fields are updated. A file that was cut out of a longer one has other numbers; `write` says so when it opens it.
- **Every number of the file is right after a save,** also in paragraphs that nobody touched. Of those only the digits are others.
- **A series is counted here as a whole or not at all.** If one of its numbers is written in other digits (`\* ROMAN`), begins anew or goes by chapters (`\r`, `\s`), repeats one (`\c`), is hidden (`\h`), names a place, or stands where `write` does not look (a text box, a note, a head, a control kept as it is), all of them stay
  the fields they are, as grey words. A new caption of such a series gets a field too. `write` shows a number of its own for it, and says at the save that another program has to update it.
- A reference to a number ("see Figure 3") follows it (below). One that stays a field stays as it is, and if the number it names has become another one, `write` says so at the save.
- A number in a note, a head or a foot is written as digits.

**Numbers of headings** (000-APP-0376). Word numbers headings by a list (in `word/numbering.xml`) that the styles of the headings name, or that the headings name themselves. `write` reads it as the rules that a document has for its levels ([format.md](format.md), section 2).

- **The list is that of most headings of a level,** by the styles or by the headings themselves. A heading of another list is shown without a number, which it keeps in the file.
- **What is read of a level:** its text (`w:lvlText`), figures (`w:numFmt`), beginning, what stands behind the number (`w:suff`), whether it goes on over the levels above (`w:lvlRestart`), and its indents, where the style says none of its own.
- **What no rule can say is not shown, and stays in the file:** a list that begins anew at a heading (`w:startOverride`), or a text that names a level below its own. So do the letters and the colour of the number itself (`w:rPr` of the level).
- **A file stays as it is** while the rules are those it was read with. A new heading gets the list its fellows have.
- **With other rules** the file gets a list of its own for them, named by the styles `heading 1`…`heading 6`. What headings say of the old list goes, and their indents stay as they were. A heading without a number says `w:numId w:val="0"`; so does the title of a list of contents, whose style is made from that of a heading.
- In the lines of a list of contents the numbers are words before the heading's, as Word has them.

**References** (000-APP-0377). A field `REF` or `PAGEREF` is a reference here if it says of a heading, a caption or a paragraph what one can say in a document ([format.md](format.md), section 2). Else it stays the field it is, shown with the words it has.

- **What decides is what the bookmark is around:** all words of a paragraph, or of a caption its label and number, the number alone, or the words after it. A bookmark around a part of other words, over several paragraphs or in a part of the file that `write` does not read makes the field stay.
- **`\n`, `\r` and `\w`** ask for a paragraph's number. They are read for headings whose numbers `write` counts, `\r` and `\w` only where the number names all levels above it, as the three say the same then. A number of a list's item stays a field.
- With `\p` (above or below), `\d`, `\f`, `\t` or a form of its own (`\* Upper`) it stays a field, and so do `NOTEREF`, `STYLEREF`, and one whose result has other looks in it, a picture or several paragraphs.
- **They say what is there now.** If the file has other words in some, `write` tells how many when it opens it. Word does the same when fields are updated.
- **In the file each keeps its field** and its bookmark, and only the result changes. If the bookmark is no longer around what is said, as after words were typed behind it, the paragraph gets a new one. A new bookmark has the paragraph's name, or `_Ref100000001`…
- **The pages** stay the file's own while its headings and its paper are those it was read with. Else they are those that `write` lays the text out on.
- One that leads nowhere becomes the words it shows, and the list before the save says so.

**Lists of contents** (258-APP-0367). In the document a list is its title and how far down it goes ([format.md](format.md), section 2); the file has its lines too, as they were made last.

- **Which ones are lists here:** a field that has the headings of the whole text from the first level on, by their styles or their outline levels (`\o`, `\u`), with or without a control and a title. It may have links, no numbers in the web view,
  and tabs and line ends of the headings (`\h`, `\z`, `\w`, `\x`). One of other styles, of a part of the text, of captions or of entries, or without numbers (`\t`, `\b`, `\c`, `\f` where the text has such entries, `\n`, `\s`) stays a thing
  shown as grey words. So does one with recorded changes, comments or notes in its lines, a break of the page in its title, or paragraphs in its control that are neither the title nor lines.
- **The lines stay as they are in the file** as long as the words, levels and order of its headings and the paper are those the file was read with, and the list goes as far down as it did. Then the numbers of the pages stay the file's own too. On the pages of `write` a list always has the numbers of these pages.
- **Otherwise all of its lines are made anew,** whoever made the file. Each has what stands before its heading, a number of the headings' list or one that was typed there with a tab after it; the heading's words; and the page. It leads to a bookmark at the heading,
  the one that is there or a new one (`_Toc100000001`…), and has `PAGEREF` around the number, so that Word and LibreOffice can renew it. A heading in a cell without a bookmark gets none, as its table would be written anew for that; its line has the number and no link.
- **How the lines look** is taken from those the list had, for each level; a level that had none gets the style `toc 1`…`toc 6`, which is added if the file has none. The title stays its own paragraph, with its style.
- **The pages are those `write` lays the text out on,** with all changes accepted. Another program may set the text on others. It shows the numbers of the file until the list is renewed there; `write` does not ask for that when the file is opened.

**Comments** (258-APP-0346):

- The comments' parts are written anew only when a comment was changed, and then only that one: the others keep their bytes. Lists,
  tables and looks inside of a comment stay until its words are changed.
- One that no mark in the text names is not shown and stays in the file.
- An answer that has no marks of its own is shown with the comment it answers.
- A comment on words of a footnote gets its mark at the note's sign in the text: LibreOffice 24.2 does not open a file with a
  `w:commentRangeStart` in a footnote. The list before the save says so.
- A comment on a place that has answers is written as a range with nothing in it, or LibreOffice would lose the answers.

**Changes that were recorded** (258-APP-0347), with who made them and when:

- They stand in the text as words with a mark of their own, so a paragraph with changes can be edited as any other. What is accepted
  or taken back is written that way; the others keep their names and dates.
- A row of a table that was put in or taken out as a whole (`w:trPr`) goes with its cells, and the rows that stay close up.
- Words that were moved are read as taken out there and put in here, each settled by itself. They stay moved words in the file as
  long as nobody settles them.
- **Changes of looks** (`w:rPrChange`, `w:pPrChange`), of cells and of a table's width are kept as they are and are not shown. They go
  when all changes are accepted. `write` cannot take them back: what stood there before is not looked at.
- Changes within contents, pictures, controls and shapes, which are kept as things, stay with them. Those in a program's text are
  shown as if they were accepted. The line below the page names such changes when the file is opened.
- **Whether changes are recorded** (258-APP-0348) is `w:trackRevisions` in the settings (`word/settings.xml`): with it `write` records
  what is done, and a switch puts it at its place among the settings or takes it out. The other settings keep their bytes. A file
  without settings gets a part of its own for it. Word's switches for single kinds of changes (`w:revisionView`) are not looked at.
- **A row in which all words and all ends were put in or taken out by one hand** gets `w:ins` or `w:del` of its own in `w:trPr`, so that
  Word and LibreOffice take it away as a whole.

**The paper** (258-APP-0354) is what `w:pgSz` and `w:pgMar` of a section say, the gutter added to the left margin:

- **A section that begins a page begins one here,** and a part with a paper of its own if its paper is another one (000-APP-0384). One that goes on in the page (`continuous`, `nextColumn`) does neither, whatever it says of its sheet:
  of such sections one after another the paper counts that most of their text is on, the first of them if two have as much. Sizes within 0.3 mm of a named one are that one.
- **A part made here** gets a section of its own: the one it stood in is parted, with its columns and its heads. Behind a table, a list or code the section's end needs a paragraph of its own, as low as one can be. If a
  part goes, the section stays and goes on in the page (`continuous`). A page that begins on the same paper is said of the paragraph, and by a section only where the file has it so.
- A section may end within something that is kept whole, such as an index. What comes after that begins the part.
- A section that says no size is on Letter, one that says no margins has an inch on all sides, as in LibreOffice. A paper that leaves no
  room for text is not taken: the document is on A4 then.
- **Another paper** is written into each section that had the old one: only the numbers that are others now, with `w:orient`, and without the
  printer's number of the old size (`w:code`). Sections with other sheets, and columns, stay as they are.
- A file without a section gets one at its end.

**Columns** (000-APP-0418) are what `w:cols` of a section says: how many (`w:num`), how far apart (`w:space`, half an inch if it says nothing), each of its own width where the section says so (`w:equalWidth="0"` and a `w:col` for each), and a line between them (`w:sep`). The pages and a PDF have them so; they are not made or changed in `write`, and the file keeps them:

- **Where the columns end:** before a section that goes on below them (`continuous`) they are as high as one another, and no higher than they must be. Before a page's end, and at the end of the text, they are filled one after another.
- **A section of the type `nextColumn`** goes on in the next column of the one before it if it has as many columns, more than one. Else it begins a page. So Word does it ([knowledge/79](../../knowledge/79-columns-in-word-files.md)).
- **A `w:br` of a column** within a paragraph goes on in the next column, in the last one on the next page. A section whose columns are ended so is not made even beyond it.
- **A paragraph** that goes on in a column of another width has its lines there as wide as that. One with a picture beside its words keeps its width, and so does a table that is parted.
- **A table** that is wider than its column and has others beside it is made as wide as the column, with what it may stand out of it.
- **The notes** of a page stand at the foot of the column that names them.
- **An empty paragraph that only carries a section's end** takes no room, unless it is all that the section has.
- **What is not done:** pictures whose place is said from the page or its margin count from the column their paragraph is in, as they do from the text elsewhere; one that is wider than its column lies over the next one, whose words do not go around it. Numbers of lines (`w:lnNumType`) and lines around pages (`w:pgBorders`) are told and kept.

**How the kinds of paragraphs look** (258-APP-0356) is what the styles of the file say, with all they are based on, the file's own
defaults (`w:docDefaults`) and, below these, Times New Roman at 10 points in single lines:

- **Each of the eleven kinds has one style there:** the one that most words of that kind have, else the one with Word's name for it. For the
  body the words outside lists, tables and notes count, and all that have the usual style. A style counts only if it makes the kind by itself.
- **A font is one of three sorts:** its name tells, or the file's table of fonts (`w:family`, `w:pitch`); the names of a theme's fonts
  (`w:asciiTheme`) come from the theme. The name itself stays in the file.
- **What the table holds** is what [format.md](format.md) lists in section 2. Letters that are higher or wider (`w:position`, `w:w`), their pairs (`w:kern`) and the like stay in the style
  and are not shown. Sizes are of half a point there: `write` tells before a save that another one is rounded.
- **Another look goes into the styles, not into the paragraphs:** the kind's style gets what is different, at its place in the schema's
  order, and the text keeps its bytes. A font that the file has already for such letters is taken by its name; otherwise it is
  Times New Roman, Arial or Courier New.
- **Other styles that are used** follow where they had the same as the kind's one: a second style of the text gets the new size if it had the old one.
  Styles of cells, notes, heads and feet of pages follow in their letters, but keep their room and their indents; those of items keep
  their indents.
- **Whether a list is loose** is seen by the room around its paragraphs, which another look changes. The items keep what they say then, and are
  not written anew for it.
- A style that the text names and the file does not have stays missing: a new one gets another identifier.

A new file has the document's paper, and styles under the names Word gives its own, which look as a new document does here.

**Letters and sizes of words** (258-APP-0357) are what their runs say (`w:rFonts`, `w:sz`), or the style of characters they name:

- **A font** is taken for one of the three sorts as above. One of a single width is the mark of code. Other letters chosen in `write` are named by the font that a kind of the file
  has for them, else Times New Roman or Arial. Fonts of other scripts (`w:eastAsia`) stay.
- **A size** is of half a point. A finer one is rounded, which is told before a save.
- **Words that say what their kind has anyway** go on saying it, so another size of the kind is not theirs, as in Word. Only a copy in Markdown or
  as a web page leaves it out. A run that nobody touched keeps its bytes.
- **A style of characters** that gives letters, a size or room between them goes from words that are to have none; what else it gave them is said of them then.
- **How far apart letters are** (000-APP-0422) is `w:spacing` of words, in twentieths of a point: of a run, of its style or of a kind of paragraphs, by the same rules. More than 100 points, or 20 closer, is as much as that here. What a drawing says of its own words (`spc` of `a:rPr`, in shapes and in titles of charts) is not looked at.

**Room, lines and indents of single paragraphs** (258-APP-0358) are what a paragraph says itself (`w:spacing`, `w:ind`), what its list says, and what its
style has otherwise than the style of its kind. That goes for the letters, sizes and colours of its words as well: a paragraph of a style `Address`
is one of the body here, with the room and the letters of `Address` as its own.

- **Written** they stand in the paragraph alone (`<w:spacing w:before="760"/>`), in place of what it said, and only where its style in the file has
  something else. The style stays, and so does all that `write` does not know.
- **A paragraph that follows its kind** follows it in the file too: another size of the body goes into its style, not into each paragraph.
- **In a list** the room between items whose list stands close is not shown, as in Word (`w:contextualSpacing`).
- **Elsewhere that word is `room-between=no`** (000-APP-0385), of a style or of a paragraph. Word leaves the room out between two paragraphs of one *style*, `write` between two of one *kind*. Where that is not the same,
  as between the last item of a list and a text of the same style, or two styles that are both the body here, the paragraph says a room of 0 at the side meant and is not close (`room-between=yes above=0pt`): it
  looks as in Word. So it is when a file is written: `<w:contextualSpacing/>` stands where the styles there have the same effect, else a room of 0. When the body's kind is made close, items of lists that stand apart say `<w:contextualSpacing w:val="0"/>`, for their style follows the body's.
- **How far items stand in** stays in the file and is not shown: a list here has steps of its own.
- **What a style of tables says of the paragraphs and the words in its cells** (the `w:pPr` and `w:rPr` of the style and of its `w:tblStylePr`) is not looked at, and neither is the style that a note's
  paragraph has: notes look as the document's kinds have them, smaller, with what the paragraph and its words say themselves.
- A tenth of a millimetre and a twentieth of a point are the least that is told apart.

**Lines around single paragraphs and the ground behind them** (000-APP-0380) are `w:pBdr` and `w:shd`, of the paragraph itself, else of its style and those that is based on:

- **Each side is taken by itself:** `nil` or `none` takes a line of the style away. Kinds, colours and patterns are read as those of a table's cells.
- **`w:space`** is in whole points, to 31, so another room set here is rounded to that. It counts only where a line is.
- **An empty paragraph with one line above or below** and no colour of its own for it (`auto`) is what Word makes of `---`: a rule here. With a colour it is a paragraph with its line.
- **The style of a kind** (`Heading 1`, `Quote`) gives its lines and its ground to each paragraph of it as the paragraph's own. A kind chosen in `write` does not bring them.
- **Written** into the paragraph alone, only the sides that differ, and only what its style has otherwise.
- **Not shown,** and kept: a line between two alike (`w:between`), one at the outer edge (`w:bar`), and the shadow of a side that is not changed (`w:shadow`). The line below the page tells of the first two when the file is opened.

**Tab stops** (258-APP-0361) are `w:tabs` of a paragraph and of its style, and `w:defaultTabStop` of the settings:

- **A paragraph has those of its style and its own.** One that says `clear` takes away the style's at that place. Those that lead to nothing here (`bar`) are not shown; `num` of old files is one at the left.
- **They are counted from the edge of the text** in Word, whatever the indent. Here an item's and a quote's begin where their words do, so they are moved by that much, both ways. One that would then be before the words is not shown.
- **Written** in the paragraph alone, and only what differs: stops of its own, and `clear` for those of the style that are not to be. A paragraph whose tabs go where they did says nothing new. If there is no tab in it, and none was set here, nothing is written either.
- **Without `w:defaultTabStop`** tabs go by half an inch (17.15.1.25), 12.7 mm.
- What a level of numbering says of stops (`w:lvl`) is not looked at, since a list has steps of its own here. A tab to a place on the page (`w:ptab`) is a thing that stays in the file; on the pages of `write` it leads to the left, the middle or the right of the text's room.

**The widths of a table's columns, and where it stands** (258-APP-0359). A file says them in up to four places, and they do not always agree:

- **How wide the table is** is `w:tblW`: a length, a part of the text's width (`pct`, in fiftieths of a per cent), or `auto`. The widths of the columns are those of `w:tblGrid` if
  their sum is that length within a twentieth; else what the cells say (`w:tcW`), or the grid, made as wide as the table.
- Many libraries write a grid of even columns that has nothing to do with the table (`gridCol` 1000 each, `100 %`). Where the table is a part of the text and
  its grid is even, the cells' own widths count, if each column has one.
- **With `auto`** the grid counts if some cell says a width or the layout is `fixed`. If nothing says any, the columns are as wide as their words need.
- **Where it stands** is `w:jc`, and at the left `w:tblInd`. In files of Word 2010 and before (`compatibilityMode` below 15 in the settings, or none) the words of a table begin where the text does and
  its border stands out by the room in a cell (`w:tblCellMar`, else 0.075 inch); since 2013 the border begins there.
- **A table nobody spread out otherwise** keeps what the file says, to the byte. One that was gets `w:tblW`, `w:jc`, `w:tblInd` and a fixed layout, a new grid and
  `w:tcW` in its cells, and keeps the rest: its style, borders and colours. If its columns are to be as wide as their words need, the width is `auto`, and the grid is a guess by the
  number of letters, for programs that do not reckon it.
- What a table's style says of its indent, tables that text flows around (`w:tblpPr`) and those that run from right to left are not looked at.

**How the cells of a table look** (000-APP-0378) is said in up to five places, each over the ones before it (17.7.6):

1. the table's style and those it is based on, for all cells;
2. the parts of that style (`w:tblStylePr`) which the table shows (`w:tblLook`): bands of columns, bands of rows, the first and the last row, the first and the last column, the four corners;
3. the table (`w:tblBorders`, `w:tblCellMar`, `w:shd`);
4. the row, for a table within the table (`w:tblPrEx`);
5. the cell (`w:tcBorders`, `w:tcMar`, `w:shd`, `w:vAlign`).

- **All rows of a head that comes again on each page are the first row** for the style, and the bands begin after them. The standard speaks of one row, but so Word tells of them itself (`w:cnfStyle`; [knowledge/59](../../knowledge/59-docx-files-changed-in-place.md)).
- **Where nothing says a line there is none.** A table of a library that names no style has no lines in Word, and none here.
- **Between two cells** a line that a cell says goes before that of the style's part, and this before the table's; of two that are said in the same place the heavier is seen.
- **Kinds of lines:** `single`, `dotted`, `dashed` and `double`. Other dashes are dashed ones here, `triple` and those of a thin and a thick one are double, waves and the like whole lines. Thicker than 12 pt is none. A pattern behind a cell (`pct25`) is the colour it makes all in all.
- **The height of a row** is `w:trHeight`: the least, or with `w:hRule="exact"` the height itself. Word cuts words that find no room in it; here they are seen, and the row is higher.
- **Written** into the cell that was changed, side by side with what it says already, and the height into its row. The table and its style keep what they say. A new table says for all cells what most of them have.
- **Not looked at**, and kept: lines across a cell (`w:tl2br`), room between cells (`w:tblCellSpacing`), words that run upwards (`w:textDirection`), rows that may not be parted (`w:cantSplit`).

**Heads and feet of pages** (258-APP-0363) stand in parts of their own (`w:hdr`, `w:ftr`), which each section names with `w:headerReference` and `w:footerReference`:

- **Each page has those of its section** (000-APP-0419), the one that its first words are in. One that a section does not name it has from the section before it; the first section's are empty then.
  Those of even pages count with `w:evenAndOddHeaders` in the settings, and with `w:titlePg` the first page of a section has its own. A first or an even page whose part nobody names has an empty head, and not that of all pages.
- **"The head of the pages" is that of one section:** of the sections on the first part's paper the one whose heads and feet most of the text has. "The head of the first page" is that of the document's first page.
  What other sections have is "the head of some pages", each once, on all pages that have it. In the view without pages all of them stand after the text, as the others do.
- **If the end of a section is taken out,** its words are in the next one and have the heads of that. Only those of the section that "the head of the pages" belongs to go on with its words.
- **Heads of even pages made by the menu** are those of that section. In the others the pages of even numbers stay as they were.
- **A file of another kind** has one head for all pages. Before a document with others is saved as Markdown or `.odt`, the list names them.
- **How far they stand from the paper's edges** is `w:header` and `w:footer` of `w:pgMar`.
- **The page's number and how many there are** are the fields `PAGE` and `NUMPAGES`, in the text too. The same numbers are in lists of contents and in references to a page.
- **The pages are numbered as the sections say** (`w:pgNumType`, 000-APP-0419): on from the section before, or from `w:start` on, in the digits of `w:fmt` that lists have here as well, such as `lowerRoman` or `upperLetter`.
  The first page of a section of the type `evenPage` or `oddPage` has the next number that is even or odd. Word prints an empty page for a number left out; here there is none.
  - A section that goes on in the page (`continuous`) and begins anew counts that page as its first, so the next one is its second. These are the words of the standard (ECMA-376-1, 17.6.12); what Word does there was not seen ([knowledge/80](../../knowledge/80-heads-and-page-numbers-in-word-files.md)).
  - Other digits, and the numbers of chapters before those of pages (`w:chapStyle`), stay in the file; the pages have plain digits then, and `write` says so when it opens the file.
- **A file has the numbers that are in it.** Where a document of `write`'s own shows the page's number below a page without a foot, a `.docx` file shows none, as in Word. So the pages of a new document lose
  these numbers when it is saved as `.docx`. "The page's number" in the menu Insert puts one into the foot, and that is in the file.
- **What is changed goes into its part,** whose other blocks keep their bytes. A new head or foot gets a part, its relation, its entry in `[Content_Types].xml` and a reference in the section that "the head of the pages" belongs to,
  one of the first page in the first section. Of one that was taken off the part stays with an empty paragraph in it, so its words are gone from the file.
- **A part that several sections have** is changed for all of them, since it is one.
- **Comments** have no place there (ECMA-376-1, 11.3.9, does not let a head lead to them), and neither have notes. The list before a save names comments that would be lost.
- **A number in a frame** (`w:framePr`), as Word puts one into a corner, stands at the side that the frame has, on a line of its own. Text boxes and other frames are things that stay, and are not shown.
  Pictures there stand where the file puts them, also behind the words or over the whole page (000-APP-0381).

## 3. Saving

1. The document is made to fit the file; what the file cannot say is counted, and listed before the save (MC-11.5).
2. The untouched blocks are written as bytes, the others anew, first with all they have in the file.
3. **What was written is read again and compared** with what was meant. A block that differs is written once more with less of the
   file's own, and a list from its beginning, twelve times at most. If a paragraph still differs, the program goes to it and asks.
4. The parts are packed, each with its relations and its entry in `[Content_Types].xml`: a picture by the end of its name, or by its whole
   name if the file says something else of such an end.

**What a `.docx` file has no place for:** the language of a program's text, blocks and tags of HTML, a Markdown file's own first
lines, a second mark of one note (it becomes the note's number), a note that nothing points to. A note within a note comes to stand
after the one it is in.

A text that takes more than 32 MiB in its part can be saved, but `write` itself will not open it again. The list before the save
says so.

## 4. Reading apart

A worker reads the file, as it does `.odt` files ([odt.md](odt.md), section 5), with the same bounds. Besides them: 8192 styles, 32 of
them based on one another, and fields 64 deep.

**What is refused by its name:** a file with a password; the old Word files, `.doc`, which `read` shows; `.rtf`; workbooks, which
`calc` opens; presentations; an archive whose names lead out of it or stand twice; a file that ends early.
