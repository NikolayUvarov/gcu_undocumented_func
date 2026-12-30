# FictionBook 2 files: how the format is, and how its files are

What [266-APP-0275](../issues-done/266-APP-0275-read-shows-fb2-books.done) and [266-APP-0276](../issues-done/266-APP-0276-the-pictures-of-fb2-books-in-read.done) learned while writing FB2 for `read` (`read/src/fb2.rs`, `libmind/src/xml.rs`). Figures were measured on the host on 2026-12-24 with the code of that task.

## The format

From its schema, [FictionBook.xsd](https://github.com/gribuser/fb2) of the format's author (fetched on 2026-12-24, SHA-256 `db2c0a239f4654db…`; read, not taken into the repository):

- **One XML file:** `description`, then one `body` or more, then `binary` elements with the pictures in Base64.
- **The description** has `title-info` (the book: authors, title, annotation, date, series, translators), `src-title-info` (the original of a translation), `document-info` (who made the file) and `publish-info` (the paper edition). Only the first is about the book: an `author` in `document-info` is the file's maker.
- **The first `body` is the book.** One with a `name` after it holds notes: a `section` with an `id` for each. A link to a note is `<a type="note" l:href="#id">`; the prefix of `href` is whatever the file binds to XLink, so attributes are told by their local names.
- **A `section` holds either sections or paragraphs**, and may have a title, epigraphs and an annotation. `title` holds paragraphs, so a title may have several lines.
- **Paragraphs:** `p`, `subtitle`, `v` (a line of verse, within `stanza` within `poem`), `text-author`, table rows. `cite` and `epigraph` hold paragraphs. `empty-line` is an element of its own.
- **Pictures:** `<image l:href="#id"/>` names a `binary` by its `id`. It stands between paragraphs, within one or in a title, and has `alt` and `title` for its words. The cover is an `image` in `title-info`'s `coverpage`. The schema asks for a `content-type` of a `binary` without naming the kinds; `read` goes by the bytes.
- **Within a paragraph:** `strong`, `emphasis`, `strikethrough`, `code`, `sub`, `sup`, `a`, `image`, and `style` with a name of its own.

## What files are like

29 books in the public domain from [lib.ru's classics](http://az.lib.ru) (fetched on 2026-12-24 for measuring only; they are not in the repository), 1.6 KB to 2.5 MB of XML, all made by that library's converter:

- **All are well formed**, in UTF-8, each in a ZIP archive with one file.
- **`read` loses none of their text:** the characters of their bodies, spaces aside, are as many as Python's `xml.etree` gives, in all 29.
- **The elements they use:** `p`, `title`, `section`, `empty-line`, `strong`, `emphasis`, `a`. No `poem`, `cite`, `epigraph`, `subtitle` or `image`, though many are verse: a converter's verse is paragraphs with empty lines between them.
- **A section is not always a chapter.** A collection of poems with 6410 paragraphs is one section, and a novel of 1.1 million characters has 167. So `read` ends a chapter after 32 KB of the document, wherever it is, and goes on with another that begins no page.
- **One book of the 29 is broken by its converter:** a plain text of 257 000 characters put into one `p` with its line ends. XML has no meaning for them there, and `read` joins the lines as other readers do; the book cannot be read that way. The same library's plain text of it can.
- **Titles repeat.** The body's title gives the author and the name once more, right above the first chapter's. A title right under another is kept on its page, or the first pages would have a line each.

**Not measured:** files of other makers. Their encodings (Windows-1251 above all), notes, verse and archives with names in CP866 were tested on documents of our own (`tests/read_host.rs`).

## Reading XML that may be broken

- **A `<` in the text, a tag never ended, a paragraph begun in another:** each is read as near to what was meant as can be, and counted. A tag ends at a `<` too, so a lost quote costs one tag, not the rest of the book.
- **A DOCTYPE is passed over whole.** So an entity it declares stays as it is written, and neither a file nor an expansion ("billion laughs") can come of it. The five entities of XML and nineteen of HTML that books use (`&nbsp;`, `&mdash;`, …) are known without one.
- **The encoding a file names may be wrong,** as when a file was recoded and its first line was not. Bytes that are UTF-8 with letters beyond ASCII in them are UTF-8 whatever the line says: Russian text in a code page next to never is by chance.
- **Tags are looked for in the bytes** before anything is decoded. That holds for every encoding ASCII is a part of, and not for UTF-16, which is made UTF-8 first.

## Pictures on a screen of cells

- **A picture's size is at the start of its file.** The first 4 KB hold it in a PNG always, and in a JPEG unless a long comment or colour profile comes first; then the whole file is taken from its Base64. So a chapter is laid out without a picture being decoded.
- **Pixels over cells.** On a screen of its own a program may draw between the cells (`Terminal::screen`). `read` puts the picture into the cells with quarter blocks first, and then its pixels over those cells that still hold them. So a list or the pointer over a picture needs no record of what it covers: the cell differs, and its pixels are left out.
- **In a window there are only cells,** two dots across and two down in each: 900 by 500 pixels in 76 columns come to 152 by 84 dots or so. A lettering in a picture cannot be read there; on a screen of its own it can.
- **A page that does not part pictures is shorter,** so going back by a page's lines may stop before the page left. The way back is then the first line whose page reaches that one (`Pager::reaching`).

## What it costs

On the host (x86-64, one core) the largest of the books, 2.5 MB of XML in an archive of 636 KB, opens in 42 ms, unpacking, the search for its chapters and its contents included; a chapter is then read in 0.1 ms on average.

In QEMU x86-64 (TCG, on the same host) a JPEG of 600 by 800 is read, shrunk and shown in 41 to 51 ms, a PNG of 900 by 500 in 140 to 160 ms.
