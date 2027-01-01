# The document of `write` seen as its pages

Design page of the graphical view of the document editor ([258](../../issues-done/258-wysiwyg-document-editor.done)), written with
[258-APP-0344](../../issues-done/258-APP-0344-the-pages-on-the-screen.done). What is said here is what `write/src/desk`,
`write/src/paged.rs` and `write/src/glass.rs` do and `tests/write_desk_host.rs` and `tests/write_screen_host.rs` check on the host.
How the program is used is in [docs/tools](../tools/README.md), section 4.23. How a document becomes pages is in
[pdf.md](pdf.md), section 1: the screen and the file have the same ones, since the same code makes them.

## 1. What is seen

- **The pages lie one under another** on a ground of another colour, with their margins, fonts, pictures, notes and numbers.
- **The size:** 25 to 400 % (at 100 % an inch is 96 dots), or fitted: the text as wide as the screen, but no larger than at 100 %
  (this is how it begins), the sheet as wide as the screen, or a whole sheet.
- **Menus, dialogs and the lines above and below stay cells** of the screen's font. The program draws the pages into memory and copies
  them to where the cells are left clear. Nothing is drawn while nothing changed.
- **The sheets are as large as the document says** (258-APP-0354): the size, the orientation and the four margins are its own. In the
  menu View, "The paper and its margins" changes them.
- **Parts of a document have sheets of their own** (000-APP-0384), such as one that lies on its side for a wide table. The last field of that dialog says what the paper is for: the
  whole document, the part the cursor is in, all from here on, or what is selected. A part begins a page.
  - The line above the page and the line below it name the part and its paper, and the text view shows ` new page: A4 on its side, …` where one begins.
  - The part holds until the next one. If its first paragraph is taken out, the one after it begins the part; if its beginning is deleted from behind with Backspace, or with words of the part before, its text goes on in that part, on that paper.
  - A copy of a whole part brings its paper along, and what stands after the place it is put in keeps its own. Only text, lists, quotes and tables begin one, no cell, note or box.
  - Heads and feet are the same on all parts, as wide as the sheet they are on.
- **How each kind of paragraphs looks** (258-APP-0355) is the document's own too: letters, size, colour, lines and the room around
  them, for the body, the title, six headings, quotes and code. In the menu Paragraph, "How each kind looks" changes one of
  them, and all pages are set anew ([format.md](format.md), section 2). Of a `.docx` or `.odt` file it is what the styles of its text and
  headings say (258-APP-0356, [docx.md](docx.md), section 2).
- **Headings are numbered** (000-APP-0376) as the document says ([format.md](format.md), section 2). "Numbers of headings" in the menu Paragraph gives all levels a way of counting, says how the level of the cursor is counted, or takes the number from one heading.
  - A number is no text: the cursor stands behind it at the beginning of the words, and a press on it puts the cursor there. It changes at once when a heading before it is made, moved or taken out, also on pages far from there.
  - The lines of a list of contents, the headings in F5, a PDF and a copy as a web page have the numbers too.
- **Words with letters or a size of their own** (258-APP-0357) stand on one line with the others. The line is as high as the largest of
  them need; spaces alone make it no higher, as in Word and LibreOffice. The number of a list's item looks as the first words of it, and is smaller
  if it would not have the room.
- **Letters stand farther apart, or closer** (000-APP-0422), by as many points as words or their kind say: the last row of the dialog of looks (F2), and of that of a whole kind (Shift+F2). So much is added behind every letter and every blank, as in Word, also behind the last one of a line, and lines are broken by it. Two letters that the font has as one sign (`fi`) are two then, a sign above a letter stays there, and no letter goes back behind the one before it. A program's text keeps its columns.
- **Single paragraphs** have room, lines and indents of their own (258-APP-0358): "Room, lines, indents" in the menu Paragraph, or Shift+F6. In a
  `.docx` or `.odt` file they are what the paragraph or its style says there. The room between two paragraphs is the larger of what both ask for.
- **No room between two of one kind** (000-APP-0385) is a box in the same dialog, and in that of a whole kind (Shift+F2). Such a paragraph asks for none at the side where another of its kind stands; what the other one asks for stays.
  Paragraphs that stand in different cells, quotes, notes or boxes are not beside each other in this sense. A box in the text or a note between two of them does not part them.
- **Lines and a ground of single paragraphs** (000-APP-0380): "Lines and ground" in the menu Paragraph. How they are drawn:
  - The lines stand outside of the paragraph's left and right indents, as far from the words as is said, and take room above and below. A ground goes up to the lines; at a side without a line it ends where the words may.
  - Paragraphs one after another with the same lines, room and indents stand in one frame, and the room between them is in it. Their grounds may differ; then nothing is behind that room.
  - The first line's indent does not move the frame, unless that line stands out to the left: then the frame goes around it.
  - A frame is closed at the end of a page and begins again on the next one, with its line below and its line above.
  - So LibreOffice has it, with a file of each kind of frame side by side. Words without a colour are white on a dark ground.
- **A table is as wide as its columns say** (258-APP-0359): "Widths, where it stands" in the menu Table, or Alt+T. It stands at the left, in the middle or
  at the right of the text, or so far in or out. In a `.docx` or `.odt` file that is what the file says. It may stand out of the text into the
  margins, to 5 mm from the paper's edge; one that would be wider has all its columns made less wide. A table that says no widths has columns as wide as their words need.
- **Text in columns** (000-APP-0418, `write/src/pages/columns.rs`) is shown as a `.docx` file has it, with the line between the columns, and so is a column or a page that ends within a paragraph: [docx.md](docx.md), section 2. In Markdown and in `.odt` files text has one column, and no command makes others.
- **The cells of a table** have the lines, the ground, the room and the height that are said of them (000-APP-0378): "Lines and grounds" in the menu Table. How they are drawn:
  - A line lies with its middle on the edge between two cells. Where lines meet, the heavier goes over the lighter one. Of a table or a row that is parted between two pages each part has its lines above and below.
  - The first words of all cells of a row stand equally low, below the largest room that one of them asks for, as in Word and LibreOffice.
  - A row with a height of its own goes over leaf as a whole if it finds no room. One that is higher than a page is as high as the page.
  - A table's head stays with the rows after it, unless it takes more than half of a page.
  - Words without a colour are white on a dark ground.
- **Tabs** lead to the stops of their paragraph (258-APP-0361), and the words behind one begin, end or have their middle or the point of a number there. "Tab stops" in the menu Paragraph sets them, or the
  ruler (section 5). What a stop says is drawn in the room before it: dots, dashes or a line. How the words are set:
  - After the last stop a tab goes to the next multiple of the document's distance, 12.5 mm in a new one. Where the first line stands out of the others, the place where those begin is a stop as well, as ECMA-376 has it (17.3.1.38).
  - Words that find no room before their stop stand a space away from those before the tab. A tab whose words find no room on the line goes with them to the next one.
  - A stop at the right may be beyond the paragraph's right indent, as the numbers in a list of contents have it, but nothing goes past the edge of the text.
  - In a line whose both sides are even only the spaces after its last tab grow, so what stands at a stop stays there.
- **Heads and feet of the pages** (258-APP-0362) stand in the margins above and below the text of each page, and are written in there. In the menu Insert:
  - "Head of the pages" and "Foot of the pages" lead to the one that the cursor's page has, and make it if there is none. A new foot has the page's number in it, as long as no
    head has it: without a foot each page shows its number anyway. In a `.docx` or `.odt` file it does not: such a file shows what is in it and no more (258-APP-0363, [docx.md](docx.md), section 2; 258-APP-0364, [odt.md](odt.md), section 2).
  - The sections of a `.docx` file have their own, and numbers of their own (000-APP-0419). The cursor is then in "the head of some pages", and what is written there is on all pages that have it.
  - "The page's number" and "How many pages there are" put these where the cursor is in a head or a foot. From the text they go to the end of the foot. In the text itself such a
    number may stand as well, if its file or a copy brings it.
  - "Heads and feet: which pages, where" gives the first page and the even ones their own, or takes them away, and says how far they stand from the paper's edges. The first page's are
    empty to begin with, those of even pages a copy of what all have.
  - One that is higher than its margin takes room from the text: of the pages that have it only, if these are not all. It is at the most two fifths of the paper
    high, and the text keeps an inch. What goes beyond is not seen.
- **A list of contents** (258-APP-0366, 0367 for those of `.docx` and `.odt` files) has a line below its title for each heading of the text down to a level: its words, dots, and the number of its page at the right edge of the text.
  "List of contents" in the menu Insert puts one before the paragraph of the cursor, or changes how far down the one at the cursor goes.
  - The lines of the next level stand 3.9 mm farther in. Words that come within 10 mm of the edge go on in a line below; the number stands in the last one.
  - The numbers are those of the pages as they are now, whether a page shows its number or not, such as `ii` in a `.docx` file that has them so. While pages are still being made (section 2) the lines they are not known for have dots: `…`.
  - It parts over pages between two of its lines. The title stays with the first of them.
  - A press on a line puts the cursor behind the title, for the lines are no text. With Ctrl it leads to the heading.
- **At night** the paper is dark and the letters are light. A colour chosen in the document stays, and a dark one is made lighter
  until it can be read.
- **Words that no dictionary has** are underlined with a red wavy line (258-APP-0345), which paper does not have.
- **Comments** (258-APP-0346) stand on cards beside the pages, which are cells of the screen. The words they are on have a yellow
  ground, darker for the one at the cursor, whose card a line leads to. A comment on a place has a small sign above it. Those that are
  settled have neither.
- **Changes that were recorded** (258-APP-0347): words that somebody put in have a line under them, words that were taken out one through them,
  both in the colour of who did it. The end of a paragraph that was put in or taken out is a ¶ after its words. A PDF has none of
  it: there the text is as if all was accepted. So the pages here may be others than there.
- **What paper does not have is not seen here either:** marks, HTML, what the file says of itself. The line below the
  page names what is at the cursor. If a key takes such a thing out, alone or with what is selected, `write` says so: it would go in
  silence otherwise. The text view shows them as grey words, such as `[frame: …]`.

## 2. Which pages are made

A long document has thousands of pages, and a key may change where each of them ends.

- **A page is made when it is seen.** How things stood at the beginning of a page is kept, for 64 pages at most, evenly over the
  document. A page is made again from the nearest one.
- **After a change** the pages before it stay. The others are made again as they are seen.
- **A far place is seen at once.** If the pages are not made that far, some are begun about 12 000 characters before it. Until the
  others come there, their numbers are not known: the line above says no number rather than a wrong one. When they have come,
  the page seen may end elsewhere than it did, and the line looked at stays where it was.
- **A list of contents** (258-APP-0366) changes with the words of a heading. So the pages from the first list on are made again then, not only those after the change; for any other change it is as above.
  A heading that is typed in keeps its line of the screen. Its number and those of the others are the last ones known until the pages have come.
- **While nothing is typed,** the other pages are made one by one, so that their count is known.

## 3. Where the cursor is

- A press is told by the letter that is nearest on the line, a line by its height. A place between two letters that are drawn
  as one sign (`ffi`) is a part of that sign.
- **Up and Down** go to the next line of the page and keep to the place across it. In a table they stay in the column of cells, and
  go from the last row out of it. In columns of text they go from the foot of one to the top of the next, and from text above or below to the nearest one. Notes come after the text of their page.
- **A press in a head or a foot** puts the cursor there. Left and Right, and selecting all, stay within it. Down leads from a head to the text of its page, Up from a foot; Ctrl+Home and
  Ctrl+End lead to the text's beginning and end. It is one text for all pages that have it: what is typed on one of them is on the others at once.
- What is not seen has places in the text all the same. The cursor passes them one by one, and stands where the next letter does.

## 4. Pictures

- They are read from beside the document or out of its file, made as small as they are seen, and kept, 8 million dots in all.
  - **EMF and WMF** pictures (000-APP-0414, `libmind/src/metafile/`) say what is drawn and not which dots there are. They are drawn as large as they are shown, so they are sharp at any size, and on white at night too, as their lines are made for paper. What is in them and what is not: [docx.md](docx.md), section 2.
  - Beside it is the document's directory and what is below it: the shell lends `write` nothing else (MC-3.4). For a picture in the directory above (`../pic.png`) its words are shown.
- A press selects one. Its corners then make it larger or smaller; its height follows. The line below says how much of the
  text's width it has, and that is what the document keeps, in whole percents. It is one step to undo. A key pressed meanwhile gives it up.
- **Higher, cut, mirrored and turned** (000-APP-0386): "Picture: cut it, turn it, its height" is the last item of the menu "Insert".
  - The handles in the middles of a picture's sides make it wider or higher alone. One that is turned, or small on the screen, has only those at its corners.
  - A turned one takes the room that its corners need. At an edge of the text it is that room that stands there.
  - What is cut away stays in the file. The slanting edges of one that is turned are soft on the screen.
- **What another program drew** (000-APP-0406, `write/src/figure.rs`, `write/src/desk/figures.rs`): shapes, lines, arrows, groups and canvases of a `.docx` file, as large and where the file has them, in the line of words or at a place of their own ([docx.md](docx.md), section 2).
  - They are drawn, not edited: a press selects one, a key takes it out, and it is copied with the words around it. There are no handles, and nothing is asked. A press between two shapes of a group is a press on what is behind it.
  - Edges are soft. What the file says is seen through is so.
  - **Words in shapes** (000-APP-0407, `write/src/pages/figures.rs`): set as any words of the document are, with its styles, lists, tables and pictures, in the room that the shape has for them, and turned with it. They stand at its top, in its middle or at its foot, and are of the shape's own colour where they say none.
    - Words that need more room than there is are made smaller in steps of a tenth, as far as half of their size, so that a font of another width does not push them out of their box. What does not fit then goes over the edges, the lower one where the words begin at the top.
    - A shape in such words is drawn as well, up to four within one another.
    - They are shown, not edited: no cursor goes there, and neither "Find", the count of words nor the spelling looks at them. They have the looks that the styles had when the file was opened.
  - **Pictures in groups** stand between the shapes in the order of the file, cut, mirrored and turned as it says.
  - **Charts** of a `.docx` file (000-APP-0413) are drawn and treated as shapes are ([docx.md](docx.md), section 2).
  - **Objects of other programs** in a `.docx` file (000-APP-0414), such as a part of a workbook, a formula or a button, are the pictures that the file has of them. One in the line of words stands as far below or above it as the file says (`w:position`), as formulas do.
  - What of one is not drawn, such as WordArt or a picture of a kind that `write` does not know (TIFF, SVG), the line below names when the file is opened as it does for all that is not shown; before a PDF is made, too.
- `write` reads the pictures itself, not its worker (MC-11.11), as it does for a PDF: see [pdf.md](pdf.md), section 3.
- **Its caption** (258-APP-0372) is put below it, or above a table, by "Caption with a number" in the menu "Insert": the word, its number, and what is typed.
  - A picture stays on the page with the caption after it, and a caption with the picture or the table after it, if they have room on one page. Of two that it could belong to, it belongs to the picture before it.
  - The numbers are right after each step. Where one more caption is put in, those after it change with it.
- **References** (000-APP-0377): "Reference to a heading or a caption" in the menu "Insert" lists all headings and numbered captions, and then asks what to say of the one chosen, with what that is now: its number, its words, its page.
  - They are right after each step, the pages too. A page is known only when the text has been laid out, so the lines are made with `…` in its place: no line ends elsewhere for a number of a page, and one may be longer by its further digits.
  - Ctrl and a press on one lead to what it names, and so does F11. The same item of the menu at a reference makes it another one.
- **At an edge of the text** (258-APP-0371) a picture stands with the words beside it, at the left or at the right. "Picture" in the menu "Insert", or one more press on it, asks for that.
  - It stands at the top of the paragraph it is in, wherever in its words the picture is, and at the edge of what that paragraph stands in: of an item, a quote, a cell.
  - The lines of this paragraph and of those after it are shorter down to its bottom, 9 points from it. The next line below it has all the room again.
  - Where less than 72 points are left beside it, the words go below it. So does a line that is wider than its room, as one with a large picture among its words.
    Justified words may stand closer than written, by a third of each space, before they count as wider ([258-APP-0374](../../issues-done/258-APP-0374-a-page-compared-with-its-picture.done)).
  - Several stand one below the other at an edge, or at both edges with the words between them. All that stand beside one another are on one page.
  - Tables, code, lines across, lists of contents and the end of a page come below it, and so does what follows a cell or a note.
  - Of a list beside it, the signs of the items that are deeper than the picture go to the side with their words. The others stay where they are.
- **At a place of its own** (000-APP-0381) a picture stands so far from the left edge of the text, or in its middle, and so far below the top of its paragraph, or below the upper edge of the sheet. The same dialog asks for that and for what the words do:
  they stand at both its sides, at one, above and below it, or it is over them or behind them.
  - **The mouse carries one** that is not among the words. Within 2 mm of an edge of the text, or of its middle, it stands there; with Shift held it goes without that. A key gives it up. One among the words is moved with them, and gets a place by the dialog.
  - Beside it the lines have two parts, or three beside two pictures, and the words go on from the left part into the right one. A part narrower than 72 points stays empty.
  - It is measured from the text's own edge, in a list or a quote too, but in a cell from the cell's. There, and in a note, one that takes room stays inside.
  - One that takes room is not above what is on the page already: it stands below that, or in the margin if it is the first there. One over the words or behind them stands where it says, on the margins and over other paragraphs too. It goes with its paragraph when that comes to another page.
  - In a head it is the same. In a foot, one that says how far below the sheet's edge it is stands there and takes no room; so does one in either that is higher than they may be. So does one that would end lower than a head or a foot may go. It is behind the words then.
- **A text box** (000-APP-0383) stands where a picture at a place of its own would, and the words go around it in the same way. "Text box" in the menu "Insert" asks where it stands, how wide and high it is, and for its lines, its ground and the room in it; the same item in a box or at its mark changes it.
  - **To type in it** press in it. The line below says `in box box-1`. The cursor leaves it by a press elsewhere, or by F11, which leads to its mark, and from the mark into it.
  - **The mouse carries it by its edge** as it does a picture, and its corners make it wider or narrower. One more press on the edge asks for all of it.
  - It goes with its mark: with that taken out, it and its words are gone, and come back by one step of undo.
  - Its words are light on a dark ground, if they say no colour. No word is under its lines.
  - It stays whole on a page. Of one that is higher than the page the end is not seen, and one that says a place beyond the sheet is not seen there.

## 5. The ruler, and lines of tables

`write/src/desk/ruler.rs` ([258-APP-0360](../../issues-done/258-APP-0360-a-ruler-above-the-pages.done)).

- **A strip of 16 dots above the pages** shows the sheet the cursor is on, across: grey zones for the margins, a number at every 10 mm or more, as there is room for
  them, counted from where the text begins; in a table from where the text of the cell does. "Ruler: shown / hidden" in the menu View switches it. Where the pages have fewer than six rows
  of cells there is none.
- **What has a sign on it:** the two margins (two thin lines beside the text), the first line of the paragraph at the cursor (a triangle at the top), its left and right
  indents (triangles at the bottom), and the edges of the columns of its table (blue bars).
- **Its tab stops** (258-APP-0361) have signs in the lower half: a stem with a foot to the side on which the words stand, to both sides for the middle, and with a dot for numbers. The small ticks behind the last one are
  where tabs go that no stop is said for.
  - A press where nothing is puts one there, where words begin. Drawn along it moves, drawn off the ruler it is gone, and a press that moves nothing asks for all of them in "Tab stops".
  - Two at one place are one. The upper half of the ruler takes a stop that stands under the sign of an indent.
  - It is so for all paragraphs selected: each has this stop in the place of the one that was moved.
- **A sign is moved by the mouse.** So is a line of a table on the page itself, within 3 dots of it. A dashed line over the pages shows where it would be, and the line
  below says the number.
  - It goes to whole millimetres, or to whole per cents where a table has parts of the width; with Shift to tenths.
  - The document changes once, when it is let go. That is one step to undo. A key gives it up.
  - A press that moves nothing asks for the numbers in the dialog there is for them. Beside a line of a table on a page it puts the cursor there.
- **What is changed:** the margins of the paper of the part the cursor is in; the indents of all paragraphs selected, as the dialog does it. A line between two columns gives to one what the other loses,
  so the table stays as wide. The outer ones make it wider or narrower; the left one also moves where it begins, one of a table in the middle moves both sides, and a table at the right has none at the right.
  A table that said no widths says those it was seen with from then on.
- **The limits:** 25.4 mm of text between the margins, 10 mm between the indents, 4 mm or 2 % for a column, and no table farther out than 5 mm from the paper's edge. A first line begins no farther in than half of what the others are wide.
- What begins with a picture has no first line of its own. In the middle and at the right the first line's indent counts too: words in the middle move by half of it. Lists, notes and code have no indents ([258-APP-0358](../../issues-done/258-APP-0358-looks-of-single-paragraphs.done)). The signs are not there then.

## 6. What it does not have

- **A ruler at the side:** the margins above and below, and how high a row is, are numbers in a dialog or come from the words.
- **An endless sheet** without pages. The text view is one.
- **Parts with heads and feet of their own,** or with page numbers that begin anew: a `.docx` or `.odt` file keeps what it has of them, and is shown with one kind of heads. An `.odt` file's columns are kept and shown as one.
- **Text boxes in the line of words,** in groups or turned, and those in heads and feet: a `.docx` or `.odt` file keeps them, and the pages do not show their words.
- **What else a file does to a picture:** a line around it, round corners, a shadow, other colours. The file keeps it, and the pages do not show it.
- **Lists of figures,** and lists of contents that have something else than the headings of the text ([docx.md](docx.md), section 2), stay in a `.docx` or `.odt` file as they are, and are not on the pages.

## 7. How it is checked

- **On the host,** with documents of dice:
  - the cursor is where a press on it puts it, with letters of any kind's size, larger than the page too;
  - moves go over all lines, down and up;
  - the line under an unknown word is as wide as the word;
  - pages made after changes are those of a document set anew;
  - what is drawn after any step is what is drawn at once, dot by dot, with sheets of several sizes as well;
  - what is moved on the ruler or on a page is afterwards where it was shown, and undone the document is as before (`tests/write_ruler.rs`);
  - no word, picture or line of a table lies over a picture that takes room, in any document (`nothing_lies_over_a_picture_at_an_edge`), nor do the words of heads, feet and notes;
  - pictures at places of their own stand there, with the words at the sides they say (`pictures_stand_where_they_are_told`), and under or over the words (`a_picture_is_behind_the_words_or_over_them`; for a PDF `pictures_are_behind_the_words_or_over_them`);
  - pictures are stretched, cut, mirrored and turned as they say, dot by dot on the screen (`the_screen_shows_it_so`), with room for them on the page (`a_page_has_room_for_it`), and in a PDF file (`pictures_are_drawn_as_they_are_posed`);
  - a page with one of each thing there is, `tests/data/write/page.md`, is its picture `page.png` dot by dot (`a_page_is_as_its_picture`; where a change is meant, `page_drawn_anew` makes the picture again, and it is looked at);
  - words behind tabs stand at the stops they are led to, in any paragraph with any stops (`tests/write_stops.rs`);
  - text in columns stands in them once and whole, whatever the sections say and whatever is changed (`tests/write_columns.rs`);
  - and the whole screen with keys, the mouse and the wheel at any size.
- **In QEMU,** `write_desk_check` of the suite `edit`: the pages in a window of `wm` and on the console, their colours, a menu over them,
  a press, a picture made larger, a long document counted, and the page of `page.md` as its picture, dot by dot. `write_ruler_check`: an indent, a first line, a margin and two lines of a table moved, and the file that comes of it. `write_stops_check`: stops from the dialog and from the ruler,
  the words and the dots at them, one moved and one drawn off, and the file that comes of it.
  `write_contents_check`: a list of contents from the menu, its numbers, Ctrl and a press on a line, a heading typed in, and the list in the file, a PDF and a web page. `write_contents_files_check`: a list in `.docx` and `.odt` files, its numbers and links there, opened again and made anew with the headings.
  `write_aside_check`: a picture at an edge. `write_site_check`: one at a place of its own by the dialog, carried by the mouse, over the words and behind them, and at the same dots from a `.docx` and an `.odt` file.
  `write_pose_check`: one drawn higher by the middle of its side, and cut, mirrored and turned by the menu, at the same dots from both kinds of files, and what the files have of it.
  `write_box_check`: a text box by the dialog, typed in, carried by its edge, and at the same dots from a `.docx` and an `.odt` file.
  `write_figures_check`: a group with a shape that is half seen through and an arrow, a turned triangle in the line of words and a line across half of the text, from a `.docx` file, dot by dot; the words of an upright and of a turned box and a turned picture in a second group; one taken by a press and taken out by a key; the file after a change, and its PDF.
  `write_metafiles_check`: a WMF picture and the EMF one of an object from a `.docx` file, the places and the colours of their shapes, how far the object is below the line, both taken by a press, and what the file and a PDF have of them.
  `write_captions_check`: captions from the menu below a picture and above a table, one more before them, and the numbers in the files.
  `write_references_check`: a heading's number and page and a figure's number put into the text, a heading made before them, F11, and what a PDF, a web page and `.docx` and `.odt` files have of it, with a heading changed there.
  `write_walls_check`: a table's lines taken away by the dialog, a row with a line, a ground and a height, dot by dot on the page, and what a web page and `.docx` and `.odt` files have of it, opened again and changed there.
  `write_numbers_check`: headings numbered from the menu, a heading made before others and one without a number, on the pages and in the text; a PDF, and `.docx` and `.odt` files that are opened and counted otherwise.
