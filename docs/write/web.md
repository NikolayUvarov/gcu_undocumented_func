# Web pages in `write`

Design page of web pages as documents ([258](../../issues-done/258-wysiwyg-document-editor.done)), written with
[258-APP-0353](../../issues-done/258-APP-0353-web-pages-opened.done). It says what of a page becomes the document and what does
not. What is said here is what `write/src/web` does and `tests/write_web_host.rs` checks on the host. How the program is used is in
[docs/tools](../tools/README.md), section 4.23; how a document is held in memory is in [format.md](format.md), section 3.

The rules are those of the [HTML standard](https://html.spec.whatwg.org/multipage/parsing.html) (WHATWG), in what a text shows of
them. The first version is not a browser: it runs no scripts, asks the net for nothing and looks into no other file.

## 1. The page stays as it is

A page's design, scripts and forms have no place in a document. So a page is read, and never written back:

- **What is made of it is a document of its own.** F4 asks for a name and offers `NAME.md` beside the page. A name on `.html` makes a
  copy as a web page, and asks before it goes over the page itself.
- **What is not in it is said** in the line below the text: controls of forms, drawings (SVG, `canvas`), videos, sounds, other pages in
  frames, pictures of a kind that is not known, links to places in the page that are no headings.
- **A page is one by its name** (`.html`, `.htm`, `.xhtml`, `.xht`, `.shtml`), or by its first bytes when the name says nothing:
  `<!DOCTYPE html` or `<html`, after comments and an XML line.

- **A copy as a web page** has no pages, so it is without the document's heads and feet and the numbers of pages (258-APP-0362). `write` says so before it makes one.

- **The number of a heading** (000-APP-0376) is `<span data-heading="">1.2 </span>` before its words. `write` leaves it when it reads the page: how headings are counted is in the `meta` of their kind (section 3). In pages of other programs a number is among the words, and stays there.

- **A caption** (258-APP-0372) is `<p class="caption">`, and a number in it `<span data-number="Figure">1</span>`. In pages of other programs `<figcaption>`, a table's `<caption>` and WordPress's `wp-caption-text` are captions, with the numbers they have as words.

- **A reference** (000-APP-0377) is a link with what it says, `<a href="#two" data-reference="ref-1 number">Chapter 2</a>`. What it leads to says its name in `data-write="#ref-1"`, and has the `id` made of its words, or that name if nothing else leads there. `write` makes the words anew when it reads the page. One that says a page is left out,
  as the numbers of pages are, and `write` says so before it makes the copy. Links of other programs' pages are links.

- **A list of contents** (258-APP-0366) is a `nav` with a link to each heading, without numbers of pages. A heading has an `id` made of its words as soon as a link or a list leads to it (`part-two`), and
  a second one of the same words `part-two-1`. `write` reads the list from `data-write=".contents levels=3"` at its title and leaves the lines: they are made anew. Contents of other programs' pages are the paragraphs and links they are.

- **Shapes, charts and the pictures of objects** (000-APP-0416, `write/src/desk/paint.rs`) of a `.docx` file are PNG pictures in the page, as large as on the pages of `write`, and made by what draws them there. Their words are the `alt` of the picture.
  - They are drawn twice as fine as 96 dots an inch or finer, with a longer side of 600 dots at least and 4 million dots at most, once on white and once on black. So it is known how much of what is behind a dot is seen, and the picture is clear there.
  - What is drawn beyond their edges, such as the half of a line, is in the picture too, which then stands in a `span` as large as the place of the shape. What is more than 24 points beyond them is cut.
  - One beside the words stands as a picture does (`float`). One over them or behind them is moved from the paragraph that it goes with (`position:absolute`). If its place is measured from the sheet's edge, `write` makes the pages to know how far below the paragraph that is. Where one of the first page reaches into the margin above the text, the page has as much room there (`padding-top`).
  - How far down the words are in a browser depends on its letters and on how wide its window is, so what belongs together only by standing on one page can be apart there.
  - `write` reads them as pictures when it opens the page, at the same places.
  - What is not drawn of them, or not all, is named before the page is made, as the line below the text names it when the file is opened. So are formulas and the other things that are not shown.

## 2. What a page's elements are there

| In the page | In `write` |
|---|---|
| `h1`…`h6`, `p`, `div` and other blocks | headings and paragraphs; words straight in a block are a paragraph, two `br` part paragraphs |
| `ul`, `ol`, `li`, `start`, `value`, a check box at an item's beginning | lists, with their numbers and ticks |
| `dl`, `dt`, `dd` | an item with its term in bold and its meanings below |
| `blockquote`, `pre`, `hr` | a quote, a block of code with its language (`language-…`), a line across the page |
| `table`, `rowspan`, `colspan`, `thead`, `tfoot`, `align` | a table with joined cells; the head stands first and the foot last |
| `b`, `strong`, `i`, `em`, `cite`, `u`, `ins`, `s`, `del`, `sub`, `sup`, `code`, `kbd`, `font`, `mark` | the looks of words |
| `a`, `base` | a link; one to a heading leads to its words, one to a script is none |
| `img`, `alt`, `title`, `width` | a picture, as wide as the page says; one in the page (`data:`) becomes one of the document's own |
| `float` in the `style` of an `img`, `align=left`, `align=right`, the classes `alignleft`, `float-left`, `pull-left` and their like | a picture at that edge of the text, with the words beside it |
| `data-write="from-left=60mm lower=10mm wrap=behind"` in a page of `write`'s own | a picture at a place of its own (000-APP-0381) |
| `data-write="cut=0,50,0,0% turn=30deg"` in a page of `write`'s own | a picture that is stretched, cut, mirrored or turned (000-APP-0386). For a browser it stands in a `span` as large as the room it takes, moved, turned (`transform`) and cut (`clip-path`) by its `style`. That needs its size, so one whose file is not found is only mirrored there, and `write` says so. What other programs' pages do so is not looked at |
| `<aside data-box="box-1">` in a page of `write`'s own | a text box (000-APP-0383); a browser shows it beside the words, before the paragraph it goes with |
| `math`, `ruby` | its TeX or its words; the reading in brackets |

- **A head that says nothing** of where its words stand is aligned as its column is, if all cells of that are alike.
- **A table that only puts things beside each other is none:** one with another table in it, with `role="presentation"`, or of one cell.
- **Styles** in the page's `style` elements and `style` values count for what a document has: bold, slanted, underlined, struck out,
  raised, in capitals or small ones (`text-transform: uppercase`, `font-variant: small-caps`), colours, alignment, new pages, spaces kept as they stand, and what is not shown (`display: none`). Sheets of other files,
  what stands in `@media`, and all other properties do not. White words on no colour of their own are not white on paper, and a
  link's blue is not said twice.

- **How far apart letters are** (`letter-spacing`, 000-APP-0422) is in the pages that `write` makes, of words and of kinds, and is read from those. What other programs' pages say of it is design and not looked at.

## 3. Pages of other programs

- **Notes** at a page's end become notes of the document. They are known by leading there and back, as pandoc, GitHub, LibreOffice,
  Word, Google Docs and Wikipedia write them; the arrow or the number that leads back goes.
- **Word's lists** are paragraphs with the item's sign in their words. The sign is taken off, and the item's depth comes from
  `mso-list`, or from how far the paragraph stands from the edge in a "filtered" page.
- **Google Docs' inner lists** stand beside the list they are in; their classes (`lst-kix_…-1`) say how deep they are. Its links lead
  through a page of Google's, and are led straight to where they go.
- **A page that `write` made** is read again as the same document, but for what a page does not say. Its paper stands in the page's style sheet as
  `@page` (258-APP-0354), which a browser takes when it prints; pages of others are on A4 here, whatever their `@page` says.
  A part on another paper (000-APP-0384) says it in `data-paper="paper=A4-landscape margins=20"`, for `write` alone: a browser begins a page there, and prints all pages on the first paper. The list before the save says so.
  How its kinds of paragraphs look (258-APP-0355) is in the style sheet, for a browser, and in lines such as
  `<meta name="write-heading-1" content="color=#c00000" />`, for `write`. A copy of a `.docx` or `.odt` file has the looks of its styles there.
  Letters and sizes of words (258-APP-0357) are the `style` of their `span`. Of other programs' pages they are not read: they were made for a screen.
  So it is with the room, the lines and the indents of a paragraph (258-APP-0358): a browser takes them from its `style`, and `write` from
  `data-write="above=12pt line=150%"`, in pages of its own only.
  Paragraphs of one kind without room between them (000-APP-0385) have `margin-top:0pt` or `margin-bottom:0pt` for a browser on the side it is left out at, and `data-write="room-between=no"` for `write` where the paragraph says it itself.
  Lines around a paragraph and the ground behind it (000-APP-0380) are said both ways as well, `data-write="lines=1pt,#000000 background=#fff2cc"`. In a browser each paragraph has a frame of its own. Those that other programs' pages have are not looked at.
  Tab stops (258-APP-0361) are in the same words, `data-write="tabs=80mm:center,160mm:right:dots"`. Browsers have no such thing: they show a tab as far as the next multiple of eight letters.
  And so with the widths of a table's columns and where it stands (258-APP-0359): a browser has them from the `style` of the `table` and of a `col` for
  each column, `write` from `data-write="align=center columns=30,50.8mm"`. Tables of other programs' pages have columns as wide as their words need.
  How cells look (000-APP-0378) is in the `style` of each that differs from the page's style sheet, and for `write` in `data-write="line-below=1pt,#000000 stands=middle"`. Tables of other
  programs' pages get the usual lines, whatever their style sheets say.

## 4. Encodings

UTF-8 is recognised whatever the page says of itself. Otherwise the encoding is the one it names (`meta charset`, `http-equiv`, the XML
line): Windows-1251, KOI8-R, CP866, UTF-16 or Windows-1252, which `iso-8859-1` and `latin1` stand for as in browsers. A page that names
none is looked at as a plain text is.

## 5. Bounds

- A page is 48 MiB at most, the pictures in it 32 MiB, and a document as large as any other (`editing::ROOM`).
- Elements stand 256 deep in one another, containers 32, looks of words 24: what is deeper is of the last one. A table has 1000 columns
  at most; one that says more is read as paragraphs.
- The page is read by the worker, which has its bytes and nothing else (MC-11.11). Repeated tags of 200 000 bytes, 50 kinds of them, take
  under 0.4 s each on the host, and ten times as many ten times as long.
