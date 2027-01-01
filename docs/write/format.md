# The documents of `write` and their file

Design page of the document editor ([258](../../issues-done/258-wysiwyg-document-editor.done)), written with its first part
([258-APP-0338](../../issues-done/258-APP-0338-a-document-and-its-file.done)). It says how a document is held, what its file
looks like, and why. What is said here is what `write/src` does and `tests/write_host.rs` checks on the host. How the program is
used is in [docs/tools](../tools/README.md), section 4.23.
The other kinds of files have pages of their own: OpenDocument texts [odt.md](odt.md), and Word's [docx.md](docx.md).

## 1. The file is Markdown

A document is a text file in [CommonMark 0.31.2](https://spec.commonmark.org/0.31.2/), with the tables, the ticked items and the
struck words of [GitHub Flavored Markdown](https://github.github.com/gfm/), and footnotes (`[^name]`, `[^name]: …`).

**Why not a structured format of our own.** Both diff well and open in `edit`. Markdown also:

- is what the texts of this project and most others' are written in already, so `write` opens and saves them as they are;
- stays readable where nothing knows our format;
- has a specification with 652 examples to be checked against.

What it lacks (underlined words, colours, a page's break, cells of several paragraphs) has no common signs, so those are ours, and
stand only in a file that says it is ours (section 2).

**What is read otherwise than elsewhere:** nothing that the specification gives an example of. All 652 give the same page, compared
as each character with the looks it has and the tags around it, not byte for byte. How the texts of this repository compare with
another program's pages is in [knowledge/57](../../knowledge/57-markdown-read-and-written-back.md).

- Footnotes have no specification. A note's name has no spaces; its later paragraphs are set in by four columns; the first note of
  a name stands; a mark whose note is not in the file stays text.
- A table's row may hold fewer cells than its head, or more, and those are left out, as GitHub does. A table has at most
  256 columns, and a document 400 000 cells: the lines past that stay as they are, as a block of code.
- Containers are read to a depth of 32. Deeper signs are text.
- HTML is kept as it stands, block or tag, and is not acted on. `<br>` is a line's end.

## 2. What a file of ours adds

A file whose first lines are

```markdown
---
write: 2
---
```

may also say what is below. The number is the format's version (MC-4.1): a file with another one is refused, with a message that
names both. Version 2 added comments and recorded changes. Other lines may stand between the two `---` and are kept. Without `write: 2` the same signs are
plain text, so a file of somebody else's is never read otherwise than its author meant.

| What | How it is written |
|---|---|
| A paragraph's looks | a line of its own right before it: `{.title}`, `{align=left}`, `center`, `right`, `justify`, `{page-break}`, `{above=12pt line=150% left=10mm}`, several in one pair of braces |
| Words' looks | `[words]{.underline}`, `.super`, `.sub`, `.caps` and `.smallcaps` (capitals and small ones, 000-APP-0410: the letters stay as they are typed), `.strong`, `.emphasis`, `.struck`, `color=#c00000`, `background=#ffff00`, `font=sans`, `size=14pt`, `spacing=1.5pt` |
| A list of contents | `{.contents levels=3}` before the paragraph that is its title (below) |
| A caption of a picture or a table | `{.caption}` before the paragraph (below) |
| A number that counts its series | `[#]{.number of="Figure"}` (below) |
| A name that references lead to | `{#bridge}` before a heading or a caption, the first thing in the braces (below) |
| A reference | `[#]{.reference to="bridge" by=page}` (below) |
| A picture's width | `![words](file){width=50%}`, of the text's width |
| Where a picture stands | `![words](file){align=left}` or `right`: at that edge of the text, with the words beside it; without it among the words ([pages.md](pages.md), section 4) |
| A place of its own for a picture | `![words](file){from-left=60mm lower=10mm wrap=behind}` (below) |
| A picture stretched, cut, mirrored or turned | `![words](file){stretch=150% cut=0,50,0,0% mirrored turn=30deg}` (below) |
| A table whose cells hold blocks, or are merged | lines beginning with `:::` (below) |
| A comment | `[what is said]{.comment-start id="1" author="Ann" date="2026-12-26T10:00:00"}` before the words it is on, `[]{.comment-end id="1"}` after them |
| Words that somebody put in or took out | `[words]{.insertion author="Ann" date="2026-12-26T10:00:00"}`, `[words]{.deletion …}`, one within the other for both |
| The end of a paragraph that somebody put in or took out | `[]{.paragraph-insertion …}`, `[]{.paragraph-deletion …}`, the last thing in the paragraph |
| What is done from now on is recorded as changes | `write: 2 recording` in the first lines |
| The paper | `write: 2 paper=Letter margins=25.4` in the first lines |
| A head or a foot of the pages | a note of a certain name: `[^page-head]: The report` (below) |
| The page's number, and how many pages there are | `[#]{.page-number}`, `[#]{.page-count}` |
| How a kind of paragraphs looks | `write-heading-1: size=24pt color=#c00000`, a line of its own among the first lines |
| How the headings of a level are numbered | `number="Chapter %1."` in the same line (below); `{number=no}` before a heading that has none |

```markdown
::: table
::: row head
::: cell across=2 align=center
Both columns
::: row
::: cell down=2
- a list
- in a cell
::: cell
A paragraph.

And another.
::: row
::: cell
Below the second.
:::
```

A line of braces that holds anything else is text, and so is one with no block on the very next line.
In an item with a box the braces come first, and the box stands before the words, on the line after them.

**Comments** (258-APP-0346) have the signs that Pandoc has for them, so it makes comments of a `.docx` file from ours and back
(`--track-changes=all`). `write` adds two that Pandoc reads and does not use:

- `parent="1"` makes a comment an answer to that one, on the same words;
- `.done` says that it is settled.

A comment may begin in one paragraph and end in another, and two may overlap. One whose end stands right after it is on the place
alone, and so is one that never ends. Line ends in what is said are written as in any paragraph, `\` and a new line, and in a table's
cell as `<br>`. An end without a beginning is not shown, and goes with the first change of its paragraph. The looks of the words said
(bold ones, a link) stay in the file, but `write` does not show them, and they go when those words are changed.

**Changes** (258-APP-0347) have Pandoc's signs as well. Without a name or a date there is no `author` or `date`. A mark of a
paragraph's end that stands anywhere but last in its paragraph is taken for that of its end. What a paragraph is, how a list goes on
and which row a table has are not recorded: a heading whose end is taken out takes in the words of the paragraph after it.

- Pandoc 3.1.3 reads the marks of paragraphs' ends and does not write them into a `.docx` file. Of words that were put in and taken
  out again it reads that they were put in.
- A program's text and HTML have no recorded changes: their letters stand for themselves. A line across the page has no place for
  the mark of its end either: one that was put in is an ordinary line once the file is saved.
- `recording` after the version (258-APP-0348) is `write`'s own word. A file with a word there that `write` does not know is read as
  Markdown of another program: its first lines stay as they are, and its signs are plain text.

**The paper** (258-APP-0354). A document that says nothing of it is on A4, with 25 mm at the left and 20 mm at the other sides.

- `paper=` is a name (`A3`, `A4`, `A5`, `A6`, `B5`, `Letter`, `Legal`, `Tabloid`), with `-landscape` after it for one on its side, or
  the width and the height in millimetres: `paper=100x150`.
- `margins=` is one number for all sides, or four of them: above, right, below, left, as in CSS. They are millimetres, to a tenth.
- `ends=` is how far the head of the pages stands from the paper's upper edge and the foot from the lower one (258-APP-0362): two numbers, or one for
  both. In a new document it is 12.5 mm. Neither is more than half of the paper's height.
- **A part on another paper** (000-APP-0384) begins with a paragraph that says `paper=` and `margins=`, and `ends=` where that is another, in the braces before it: `{paper=A4-landscape margins=20,20,20,25}`. The paragraph begins
  a page, and the paper holds until the next such one. A table says it in its own braces. `write` writes the paper and the margins both; if one is not there, it is that of a new document. In a cell, a note or a box only the page's beginning is taken of it.
- They stand after the version, `recording` before them. Only what is not as in a new document is written. A paper that leaves less than
  25.4 mm for the text either way, or has a side of more than 1200 mm, is a word that `write` does not know.

**Text boxes** (000-APP-0383) are written as notes are. The mark stands in the paragraph that the box goes with, and its braces say where it stands and how it looks:

```markdown
Words of the paragraph[^box-1]{align=right width=60mm background=#fff2cc} go on beside it.

[^box-1]: What the box says.

    - and an item
```

| Word | What it says | Without it |
|------|------|------|
| `width=60mm` | its width, 5 to 560 mm | it is the mark of a note |
| `align=left`, `center`, `right`, or `from-left=10mm` | where it stands across the sheet, as a picture at a place of its own does (below) | it is the mark of a note |
| `lower=`, `from-top=`, `wrap=` | how far down it stands, and what the words do, as there | at the top of its paragraph, with the words at both its sides |
| `lines=`, `line-above=` and the others, `background=` | its lines and its ground, as those of a cell (below) | a thin grey line around it, and no ground |
| `height=20mm`, `height=exactly-20mm` | how high it is at the least, or whatever its words need | as high as its words |
| `stands=middle`, `stands=bottom` | where its words stand in one that is higher | at the top |
| `room=1,2,1,2mm` | the room between its lines and its words: above, right, below, left | 1.1 mm above and below, 1.9 mm beside |

- **What a box holds:** paragraphs, lists, tables, pictures, captions, but no notes and no other box. It stands in the text, also in items, quotes and cells, not in notes or in heads and feet.
- **A box is seen once,** at its first mark. One that no mark leads to is not on the pages.
- **Its headings** are not counted and stand in no list of contents. The numbers of its captions go by where its mark is.
- A least height of 2 mm or less says nothing, since a line is higher.
- Another program shows a box as a note, with the braces behind its mark.

**Heads and feet of pages** (258-APP-0362) are written as notes that no mark leads to:

```markdown
[^page-head]: The *report*

[^page-foot]: {align=center}
    [#]{.page-number} of [#]{.page-count}

[^first-page-foot]:
```

- **There are six:** `page-head` and `page-foot` of all pages, `first-page-head` and `first-page-foot` of the first one alone, `even-page-head` and `even-page-foot` of
  those with even numbers. Each may hold whatever a note does: paragraphs, lists, tables, pictures, but no notes. One without words is an empty head, not none.
- **What a page has:** its own by these names, or that of all pages. The head and the foot are asked for each by itself, so a file with a `first-page-foot` alone has the
  head of all pages on the first one too.
- They stand anywhere in the file outside of other blocks, and those that are made in `write` at its end. A second one of a name is a note like others.
- In a file that is not ours these are the names of notes, as any others. A note of such a name in a document that becomes one of ours gets another: `page-head-note`.
- `[#]{.page-number}` and `[#]{.page-count}` may stand in the text too, and then say the number of the page that they are on.
- Another program shows the heads and feet as notes after the text, or leaves them out, and a `#` for the numbers.

**How the kinds of paragraphs look** (258-APP-0355). There are eleven kinds: `body`, `title`, `heading-1` to `heading-6`, `quote`, `code` and `caption`.
A line `write-KIND:` says how all paragraphs of one look, wherever they stand. A kind that is as in a new document has no line.

```markdown
---
write: 2
write-body: font=sans size=12pt align=justify first=12.5mm
write-heading-1: size=24pt color=#c00000 new-page=yes
---
```

| Word | Values | In a new document |
|---|---|---|
| `font` | `serif`, `sans`, `mono`: PT Serif, Arimo, PT Mono | `serif`; `mono` for code |
| `size` | 2 to 200 `pt` | body 11, title 28, headings 18, 15, 13, 12, 11 and 11, code 9.5 |
| `spacing` | how much farther apart its letters are than their font has them, in `pt`: to 100, and to 20 closer (`spacing=-0.5pt`); 000-APP-0422 | 0 |
| `bold`, `italic` | `yes`, `no` | headings 1 to 5 are bold, 4 and 6 slanted |
| `underlined` | `yes`, `no`: a line under all words of the kind (000-APP-0412) | `no` |
| `capitals`, `small-capitals` | `yes`, `no`: its words are shown in capitals, or in small ones, and keep the letters they were typed with. Both are all capitals | `no` |
| `color` | `#rrggbb` | black |
| `align` | `left`, `center`, `right`, `justify` | `left` |
| `above`, `below` | room in `pt`, to 500 | 0 and 8; headings 18 and 6, 14 and 5, 12 and 4, 10 and 3, 8 and 3, 8 and 3 |
| `line` | a part of a line's own height (`150%`), `14pt` exactly, or `14pt+` for no less | `120%` |
| `left`, `right`, `first` | how far the lines, and the first one more, are set in, in `mm`: to 300, and 100 for the first, which may stand out (`first=-5mm`) | 0 |
| `new-page` | `yes`, `no`: each begins a page | `no` |
| `room-between` | `yes`, `no`: whether there is room between two of the kind, one after another (000-APP-0385). For the body, the title, headings and captions | `yes` |

- **What a kind does not say is as the body has it.** In a new document that is all of a quote; of the title and the headings the font,
  the colour, the line and whether there is room between two of them, and the size of headings 5 and 6; the colour of code. So another font of the body is that of the headings too, until they say
  their own. A kind that has something of its own in a new document says `body` as the value to have the body's: `size=body`.
- How a heading, the title or code stands and how far it is set in is its own, whatever the body's is.
- What a paragraph or its words say themselves comes first: `{align=left}`, its room and indents, a word's colour, its letters and its size.
- **A line of 100 %** is what Word and LibreOffice mean by it: 1.146 of the letters' size for PT Serif and PT Mono, 1.15 for Arimo.
- In `.docx` and `.odt` files the same is said by their styles ([docx.md](docx.md), section 2), and a page of HTML says it in its style sheet.
- A line with a kind, a word or a value that `write` does not know makes the file one of another program, as above.

**The numbers of headings** (000-APP-0376) are more words of the lines `write-heading-1:` to `write-heading-6:`.

```markdown
---
write: 2
write-heading-1: size=20pt number="Chapter %1." gap=tab
write-heading-2: number="%1.%2" from=3
---

# The river

{number=no}
# About the author
```

| Word | Values | Without it |
|---|---|---|
| `number` | the text before the words, up to 63 bytes. `%1` stands for the number of the first level, `%2` for that of the second, and so on | the level is not counted |
| `figures` | how this level's number is written: `decimal`, `zero` (01), `roman`, `lower-roman`, `letters`, `lower-letters`, `russian`, `lower-russian`, `ordinal` (1st), `dashes` (- 1 -), `signs` (*, †), `none` | `decimal` |
| `from` | the first number, 0 to 65535 | 1 |
| `gap` | what stands between the number and the words: `space`, `tab`, `nothing` | `space` |
| `goes-on` | `yes`: the count goes on over the headings of the levels above | `no`: it begins anew after each of those |

- **The numbers are not in the text of the file.** They are made wherever the document is shown, so none is ever old. Another program shows the headings without them.
- `number=""` counts a level and shows nothing. A level names its own number and those of the levels above, not of those below it.
- **`{number=no}`** before a heading: this one has no number, and those after it are counted as if it were not there.
- **Not counted** are headings in notes, in heads and feet, and those that a recorded change takes out as a whole.
- The number looks as the headings of its level do, whatever the first words say of themselves. It is not in the plain text that is copied out of `write`.

**How far a tab goes** that no stop is said for (258-APP-0361) is a line of the same sort for the whole document: `write-tabs: every=20mm`, 1 to 200 mm. In a new
document it is 12.5 mm, which is not written.

The signs were chosen so that such a file stays readable elsewhere: the words in brackets and the braces are those of Pandoc's
[bracketed spans](https://pandoc.org/MANUAL.html#divs-and-spans), and a reader without them shows them beside the words.

**Letters and sizes of words** (258-APP-0357): `font=serif` or `font=sans`, and `size=` with 2 to 200 `pt` in steps of a twentieth.

- Letters of one width are the mark of code (`` `words` ``) and nothing else, so `font=mono` is no word here. Code may have a size.
- What a word's kind has anyway is not said of the word: such braces go at the next save. That is seven eighths of the size
  around it for code, and nine elevenths of its kind's in a note.
- Words that say nothing follow their kind when it is changed; the others stay as they are.
- **How far apart letters are** (000-APP-0422) is `spacing=`, from `-20pt` to `100pt` in steps of a twentieth: so much is added behind each letter and each blank, or taken away there. By the same rules it is not said where the kind has it anyway, and `spacing=0pt` is said where the kind has another. A program's text keeps its columns whatever is said.

**Room, lines and indents of a paragraph** (258-APP-0358) are the words of the table above, in the braces before it: `above`, `below`, `line`, `left`, `right`
and `first`, with the values they have for a kind.

- They are said of the text, headings and quotes, and in the cells of tables. In a list and in a note only `above`, `below` and `line`
  are: how far an item stands in is told by its list. Code, a line across the page and HTML have none of them.
- What a paragraph has anyway is not said of it: such words go at the next save. That is its kind's, but no room in a cell, in a note
  and between the words of a list whose items stand close.
- What it does not say follows its kind. `above=0pt` is something said: no room there, whatever the kind has.
- `room-between=no` (000-APP-0385) leaves out the paragraph's own room, above and below, beside another of the same kind in the same place (the text, a cell, a quote, a note, a box). The
  other one's room stays, unless that says it too. `room-between=yes` is for a paragraph of a kind that has none. It is said of the text, the title, headings and captions, not in lists: whether
  the items of a list stand close is the list's.
- `size=` before a paragraph without words is how high its line is. `bold=no`, `italic=no`, `underlined=no`, `capitals=no` and `small-capitals=no` before words that are
  not so though their kind is, as in a heading: Markdown has no sign for that. They are written by `write` where they are needed.
- `new-page=no` before a paragraph of a kind each of which begins a page (`new-page=yes`): this one does not.

**Lines around a paragraph and a ground behind it** (000-APP-0380) are said in the same braces with the words of a table's cells, `lines=`, `line-above=`, `line-right=`, `line-below=`, `line-left=`, `background=` and `room=`:

```markdown
{lines=1pt,#c00000 background=#fff2cc}
Do not open while it is running.

{line-left=3pt,#808080 room=0,0,0,4mm}
A remark at the side of the text.
```

- What is not said is not there: no line, no ground. `background=` is a colour or `none`.
- **`room=`** is how far each line is from the words, above, at the right, below and at the left: 0.4 mm above and below and 1.4 mm beside them if it is not said. It counts only at sides that have a line.
- The lines stand outside of the paragraph's indents. Paragraphs one after another with the same lines, room and indents stand in one frame ([pages.md](pages.md), section 1).
- Right before a table these words are the table's. In a cell, an item, a quote, a note, a head or a foot they are the paragraph's. Code, raw HTML and a rule (`---`) have none.

**A list of contents** (258-APP-0366) is a paragraph with its title and with braces before it that say down to which level it has the headings, 1 to 6:

```markdown
{.contents levels=3}
Contents
```

- **Its lines are not in the file.** They are made from the headings wherever the document is shown, so a file cannot have old ones. Another program shows the title alone.
- `levels=` may be left out and is 3 then. A document may have several lists.
- It stands in the text, a quote or an item. In a cell, a note, a head or a foot these braces are braces of a paragraph without a list.
- **What it has:** headings of the text, of quotes, items and cells too; not those in notes, nor the document's title. Of a heading's words those that are not pictures, marks of notes or recorded as
  taken out. One without words has no line.

**Captions, and the numbers in them** (258-APP-0372). A caption is a paragraph of a kind of its own, with a look of its own (`write-caption:` among the first lines). The number in it says only what it counts:

```markdown
![A bridge](bridge.png)

{.caption}
Figure [#]{.number of="Figure"}. The bridge from the south
```

- **The number is not in the file.** It is how many of the same series stand before it in the text, and one more, and is made wherever the document is shown. Another program shows `#`.
- **A series** has a name of up to 40 letters, digits, `_` and points, a letter first. Large and small letters are the same. It need not be the word before the number.
- A number may stand in any words, in a heading as well. In a note, a head or a foot it is the last one of the text before it, and is not counted.
- One that is recorded as taken out has the number it would have, and is not counted. One without a name, or with another sign in it, is the words it is.

**References** (000-APP-0377) say in the text what a heading or a caption elsewhere is: its number, its words, or its page. The paragraph has a name for that, and the reference names it:

```markdown
{#bridge .caption}
Figure [#]{.number of="Figure"}. The bridge from the south

The bridge ([#]{.reference to="bridge" by=number}, page [#]{.reference to="bridge" by=page}) is closed.
```

| `by=` | Of a heading | Of a caption |
|---|---|---|
| `number`, also where nothing is said | its number as it is shown, without a point at the end: `Chapter 1`, `1.1` | its words up to the number: `Figure 1` |
| `digits` | nothing | the number alone: `1` |
| `words` | its words | all of them: `Figure 1. The bridge from the south` |
| `rest` | nothing | those after the number and the sign that parts them: `The bridge from the south` |
| `page` | the page it begins on | the same |

- **What one says is not in the file.** It is made wherever the document is shown, after each step, so none is ever old. Another program shows `#`.
- **The page** is told on the pages, in a PDF, and in `.docx` and `.odt` files. The text view has no pages and says `[page]`. A web page is without such references, as it is without the numbers of pages.
- **One that leads nowhere,** or asks for what the paragraph has not (the number of a heading that is not counted), says `??`.
- **A name** has up to 64 letters, digits and `_`, `-`, `.`, `:`, one of the first three first. If two paragraphs have the same, the first is meant. `write` gives names itself (`ref-1`) and never shows them.
- **A copy of a paragraph** gets a name of its own if a reference that is copied with it leads to it, and that one leads to the copy then. Else it has none, and all go on leading to the paragraph that was there.
- It may stand before any paragraph with braces. `words` and `page` of a paragraph that is neither a heading nor a caption are what a `.docx` or `.odt` file may ask for.
- A heading's words may have references in them. What such a one says of another's words is left out where the heading is referred to, so that nothing goes round in a circle.
- What it says looks as the reference does. In what is copied as plain text it is words.

**A picture at a place of its own** (000-APP-0381) says it in the braces behind it, how far across and then what else there is to say, in any order:

```markdown
![The bridge](bridge.png){from-left=60mm lower=10mm wrap=left width=30%} The words beside it.
```

| Word | What it says | Without it |
|------|------|------|
| `from-left=60mm` | so far from the left edge of the text, or before it with a minus. `align=left`, `center` or `right` in its place are the edges and the middle | it is among the words, and the words below are not for it |
| `lower=10mm` | so far below the top of its paragraph, or above it | at its top |
| `from-top=50mm` | so far below the upper edge of the sheet, in the place of `lower` | |
| `wrap=` | what the words do: `both` stand at both its sides, `left` and `right` at that side of it, `apart` above and below it; it is `over` them, or `behind` them | `both` |

- **Millimetres** with one digit behind the point, up to 1200 mm each way. A picture with one of these words is no wider than 250 % of the text, any other than 100 %.
- `align=center` alone is such a place too: the words are at both its sides.
- Braces that say how far down without how far across, or both `from-left` and `align`, are no braces of ours, and stay the text they are.
- So do these words before a paragraph or behind other words.
- Other programs show the picture among the words.

**A picture that is not shown as its file has it** (000-APP-0386) says so in the same braces. What is said is done in this order:

| Word | What it says |
|------|------|
| `cut=10,5,0,2.5%` | so much of it is away above, at the right, below and at the left, in hundredths of the whole picture; less than 0 is empty room there. 1 % of each side is left at least |
| `stretch=150%` | how high the rest is, in hundredths of what its width gives; 1 to 6000 |
| `mirrored` | its left is at the right |
| `turn=30deg` | turned around its middle, as the hand of a clock goes; 0 to 359.9 |

- **`width` and the place** are those of what is left of it: the width before it is turned, the place that of the room it takes once it is turned.
- One digit behind the point. A number out of these limits makes the braces no braces of ours.
- Other programs show the picture whole and upright.

**Tab stops of a paragraph** (258-APP-0361) say where the words behind its tabs stand. They are in the braces before it too:

```markdown
{tabs=80mm:center,120mm:decimal,160mm:right:dots}
Item&#9;in the middle&#9;12.50&#9;7
```

- **A stop** is how far it is from where the text begins there: from the edge of the page's text, or of an item, a quote or a cell. The paragraph's own indents
  do not move it. It is 0.1 to 500 mm, to a tenth, and a paragraph has up to 64, each at another place.
- **How the words stand at it** follows a colon: they begin there if nothing is said, `center` has their middle there, `right` their end, and `decimal` the point or comma of the first number
  in them, or their end if there is none.
- **What leads there** may follow after one more colon: `dots`, `dashes`, `line` or `middots` in the room that the tab leaves (`160mm:right:dots`, `50mm:line`).
- **A tab goes to the first stop behind the words before it.** After the last stop, and where a paragraph has none, it goes to the next multiple of the distance that the document has (`write-tabs`, above).
- Text, titles, headings and quotes have stops, in lists, notes and cells too. Code has none: a tab there is a letter of the program.
- **The tab itself** is that letter in the text. At the beginning or the end of a paragraph or a cell, where Markdown would take it for the sign of code or for nothing, it is written `&#9;`. Other programs show one space for it.

**The widths of a table's columns, and where it stands** (258-APP-0359) are in braces before a `|` table, or after the words `::: table`:

```markdown
{align=center columns=30,50.8mm}
| a | b |
|---|---|
| c | d |
```

- `columns=` has a number for each column, with one `mm` or `%` after the last. A column is 1 to 1000 mm wide, to a tenth, or 1 to 100 % of the width there
  is, to a tenth: that is the text's, or the inside of the cell that the table stands in. Without it, columns are as wide as their words need.
- If there is another number of columns than of widths, those that are too many are left out; if there are too few, none counts.
- `align=center` or `right` is where the table stands. At the left, `indent=5mm` says how far in it begins, and `indent=-2mm` that it begins that far
  out of the text; to 200 mm.
- `page-break` in the same braces begins a page with the table, and `paper=` and `margins=` a part on another paper (above).

**How the cells of a table look** (000-APP-0378): their lines, the ground behind them, where their words stand, how high their rows are and the room around the words. What nothing is said
of has grey lines of half a point, shade behind the head's cells, its words above, and room of 1.1 mm above and below them and 1.9 mm beside them.

```markdown
::: table lines=none
::: row head
::: cell line-below=1.5pt,#c00000 background=#deebf7 stands=middle height=exactly-12mm
Item
::: cell line-below=1.5pt,#c00000 background=#deebf7 stands=middle
Price
::: row
::: cell
Tea
::: cell
2.50
:::
```

- **After `::: table`** stands what most of its cells have, and after `::: cell` only what one has otherwise. A `|` table has the words in the braces before it, where all of its cells look the same; else it is written with `:::`.
- **`lines=`** is all four lines of a cell, and `line-above=`, `line-right=`, `line-below=` and `line-left=` are one each: `none`, or how thick (`0.125pt` to `12pt`, in steps of an eighth), how drawn (`dashed`, `dotted`, `double`; nothing
  is a whole line) and the colour. A `double` line is two so thick, with as much room between them.
- **Two cells share the line between them.** If they say different ones, both get the heavier: the thicker, then the darker.
- **`background=`** is a colour, `none`, or `head`, the shade of a head. Words that say no colour are white on a dark ground.
- **`stands=`** is where words stand in a cell that is higher than they need: `top`, `middle`, `bottom`.
- **`height=`** is said at the first cell of a row: `10mm` is the least, and with `exactly-10mm` the row grows only for words that would not be seen. 0.1 to 560 mm.
- **`room=`** is the room above the words, at their right, below and at their left: `room=1.1,1.9,1.1,1.9mm`, each to 50 mm.
- **A row that has fewer cells than the longest one** gets empty ones at its end.

**A copy of a `.docx` or `.odt` file as Markdown or as a web page** gets kinds that look as most of its words and paragraphs do. Other programs say the letters and the size
of each stretch of words again, and the room and the indents of each paragraph; if more than half of a kind's words or paragraphs say something, it becomes the kind's, and only
the others say their own. What is seen is the same. Notes and code follow their kind and are not counted. Paragraphs in lists, tables and notes would
have braces in each item and each cell: in a copy as Markdown what they say of their room, lines and indents is left out, and `write` tells how many had
some before it saves.

**A document becomes one of ours by itself** when it is given a look Markdown has no signs for, another paper, or a kind of paragraphs that looks otherwise: `write: 2` is added at its next
save, and what stood in it as text and would now mean something gets a `\`.

## 3. A document in memory

A document is a row of paragraphs, not a tree. Each paragraph has

- its kind: body, title, heading of six levels, code, a rule, a block of HTML, the file's first lines;
- the containers it stands in, the outermost first: a quote, a list's item, a table's cell, a note, a head or a foot of the pages. Two paragraphs stand in one
  quote or cell when the same number is there;
- what it says of itself beside its kind: where its lines stand, its room, lines and indents, a new page;
- its text, with the look of each stretch: strong, slanted, struck, code, underlined, raised, lowered, in capitals or small ones, a colour, a colour behind,
  letters, a size and room between them of their own, a link. A picture, a note's mark and a tag of HTML are one character each that refers to the thing.
- the comments that are on a stretch, as a part of its look. So editing the words needs nothing more: what is typed among them has
  the comment, and one whose last word is taken out is gone. A comment on a place is one character of its own. A file's marks
  of where comments begin and end are taken out of the text when it is read, and put in again when it is written.
- the change a stretch is of, put in or taken out, by whom and when, as a part of its look too; and the same for the paragraph's
  end. Words that were taken out stand in the text until that is settled, and everything that is made of the document for
  others (a PDF, a web page, a copy, the count of words) is made as if all changes were accepted.

**Why not a tree.** What an editor does most is change a stretch of text that may begin in a list and end in a table. In a row that
is a stretch of paragraphs replaced by others, and the step back is the stretch that was there. A tree would need its nodes split
and joined for the same. The containers are found again from the row when the document is drawn or written.

## 4. Saving

**What was not changed stays as it was, byte for byte.** Each block of the file is known with the bytes it takes. A block whose
paragraphs were not changed is written as it stood, with its author's signs, line ends and empty lines. Only a changed block is
written our way: `#` for headings, `-` for lists (or `*`, where a list stands before it), `*` and `**`, ` ``` `.

- A list, a quote or a table is one block: a change in one item writes the whole list anew.
- The definitions of links (`[name]: address`) stay, wherever they stand. A changed paragraph's own links are written with their
  addresses.

**Saved in another directory, a document leads where it led** (000-APP-0387, `write/src/elsewhere.rs`). `[plan](b.md)` in `docs/a.md` is
`[plan](../b.md)` once that is saved as `docs/out/a.md`, and an `.odt`, `.docx`, web page or PDF made there has that address too:

- **Which:** addresses without a scheme that do not begin with `/`, `#`, `?`, `\\` or `www.`: of links, of definitions, and of pictures that
  stay beside the document. What is behind a `#` or a `?` stays. An address that climbs above the volume stays as well.
- **From where:** from the directory the document's file is in. A new document has none: what is typed there is meant for the directory
  it is first saved in, but for a picture that is there already from the root. What was copied leads from the directory of the document it is taken from.
- A block with such a link is written anew, any other stays. In an `.odt` or `.docx` file the address alone is changed, wherever it is:
  `xlink:href` in the first, relations to files outside in the second (links, linked pictures, frames, parts of a master document).
- **A copy** (a web page, a PDF, or a file that lacks something) has the addresses of its place, and the document keeps its own.
- **Not led:** addresses in tags of HTML within Markdown, in fields that `write` keeps as they are, and of what a chart or a template
  of a `.docx` file is linked to.
- **A program that is lent one directory** (MC-3.4) does not open what is beyond it: a text opened as `write docs/out/a.md` shows no
  picture of `docs/`, although its address is right.

**What was written is read again before it is kept**, and compared with the document. Signs of emphasis may hide one another
(`**a**b` is strong, `**"a"**b` is not), so there are several ways to write a look, tried in turn; the last ones write the letter
beside a sign by its number (`&#98;`). If the document cannot be said as it is even when it is written anew as a whole, the writer
names the first paragraph that differs, and the program tells the user (MC-11.5).

**What is made one way** and so may change in a paragraph that is written anew:

- spaces beside a soft end of a line are one end of a line;
- a space at the edge of strong, slanted or struck words stands outside of the signs;
- an end of a line in a heading or in a simple table's cell is a space, as they have one line;
- a list is loose (its items' paragraphs stand apart) wherever an empty line has to stand in it;
- a tag that would make its line a block of HTML has a space before it;
- a block of HTML that is not ended is ended, unless it stays as it was;
- a link without words is written as its tags of HTML, `<a href="…"></a>`;
- an empty paragraph is written as `&nbsp;`, as Markdown has no empty ones, and a paragraph with that alone is read as an empty
  one. One at the document's very end is not written.

## 5. HTML

A document is written as one page with its style in it. The tags of HTML it was read with stay out, and a link that would run a
program (`javascript:`, `vbscript:`, `data:`) has no address: a page made of somebody's text brings no programs.

## 6. Time

Reading, writing and the page take time in proportion to the text, on hostile texts too: 59 kinds of them (rows of brackets, stars,
backticks, unended tags, nested quotes, names of links) are measured at two sizes by the host tests, and the larger must not
take ten times as long for four times the text.
