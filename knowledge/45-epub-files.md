# EPUB files: how the format is, and how its files are

What [266-APP-0278](../issues-done/266-APP-0278-read-shows-epub-books.done) learned while writing EPUB for `read` (`read/src/epub.rs`, `xhtml.rs`, `css.rs`). Figures were measured on the host on 2026-12-24 with the code of that task.

## The format

From [EPUB 3.3](https://www.w3.org/TR/epub-33/) (W3C; fetched on 2026-12-24, SHA-256 `f927cf3182598c55…`; read, not taken into the repository), and for version 2 from the files themselves:

- **A ZIP archive** whose first file is `mimetype`, stored, with `application/epub+zip` in it: so the first 58 bytes say what the file is.
- **`META-INF/container.xml`** names the package document (`.opf`). The package has the metadata, the `manifest` (every file with an `id`, a path relative to the package, percent-coded, and a type) and the `spine`: the documents in the order they are read, by `idref`.
- **Metadata is refined in two ways.** Version 2 has attributes (`opf:role="aut"`), version 3 has `<meta refines="#id" property="role">aut</meta>`. The cover is `<meta name="cover" content="ID"/>` in 2 and `properties="cover-image"` in the manifest in 3; the four files of version 3 from Project Gutenberg have both, Wikisource's only the first.
- **`dc:date` is the date the file was published** in the books looked at, not the work's.
- **The contents** are an NCX file in version 2 (`navMap` of `navPoint`, the text in `navLabel`) and an XHTML document with `<nav epub:type="toc">` in version 3, lists within lists. A line of the latter may be a `span` without a link: a heading of those under it.
- **Texts are XHTML**, so they are XML, and entities of HTML may be in them all the same (`&nbsp;`), as version 2's DOCTYPE declares them.
- **`epub:type`** says what an element is: `noteref`, `footnote`, `endnote`, `pagebreak`. ARIA's `role="doc-noteref"` says the same.

## What files are like

Six files of five books, in the public domain, fetched for measuring only (they are not in the repository):

| File | From | Bytes | SHA-256 |
|---|---|---|---|
| *Alice's Adventures in Wonderland*, EPUB 3 | [Project Gutenberg 11](https://www.gutenberg.org/ebooks/11) | 189 251 | `8920c32185106b53…` |
| *Pride and Prejudice*, EPUB 2 | [Project Gutenberg 1342](https://www.gutenberg.org/ebooks/1342) | 595 961 | `046872ab6d1ca5b8…` |
| the same, EPUB 3 | the same | 583 157 | `a36a798e6f65bda3…` |
| *Московия в представлении иностранцев*, EPUB 3 | [Project Gutenberg 30774](https://www.gutenberg.org/ebooks/30774) | 2 002 855 | `9bad753aaf5e7d89…` |
| Pushkin, *Красавице, которая нюхала табак*, EPUB 3 | [Project Gutenberg 5316](https://www.gutenberg.org/ebooks/5316) | 87 879 | `b6c36094b7fc6225…` |
| Gogol, *Нос*, EPUB 3 | Russian [Wikisource](https://ru.wikisource.org), by its export (`ws-export.wmcloud.org`) | 4 382 554 | `4e81e8008d2016a4…` |

- **`read` loses none of their letters:** the letters and digits of the documents, but for scripts, styles, drawings and hidden parts, are the same, each as many times, as Python's `xml.etree` gives in all six. *Нос* has six digits more, the numbers of a list, which the file leaves to the reader.
- **The cover is often there twice:** as a picture the package names, and as the first document, which holds that picture alone, in an SVG drawing. `read` shows it once.
- **A document is not a chapter.** Project Gutenberg cuts its documents by size, so one may hold several chapters, and a chapter may begin in one and end in the next. `read` begins a page at each document and at each title of the first two levels.
- **Titles repeat** as in FB2: the package's title, the title page, the first heading. Titles right under one another stay on a page.
- **Verse is a paragraph with `<br/>`** between its lines. The same element breaks lines in addresses and in titles. So lines of up to 200 bytes that were ended so are taken for verse, and longer ones for paragraphs.
- **Numbers of the printed pages** are empty elements among the words (`x-ebookmaker-pageno`) with the number in their `title`. By the format they may have it as their text, with `epub:type="pagebreak"`; `read` shows neither.
- **The bullet of a list may be in its text** too, with `display: block` for the item (Gutenberg's licence at the end of each book): a reader that adds its own shows two.
- **Decorated letters:** a chapter's first letter may be a picture. If its `alt` is that letter, it is read as the letter. If it is a description ("decorative letter П"), the word after the picture stays without its beginning, as in *Московия*.
- **Wikisource's export** carries the fonts it uses: 7.8 MB of them, unpacked, for 106 KB of documents.

**Not measured:** books from shops, books with fonts altered, right-to-left ones, fixed-layout ones. The site of Standard Ebooks gave a page in place of a file.

## A note or a link

`read` shows a note over the page and goes to any other place, so it has to tell them apart. Most of the notes looked at say nothing of `epub:type`: *Московия* has `<a href="…#pr1"><span class="footnote">1</span></a>` with a style that raises the number. A link is taken for a note's when both hold:

1. **Its look or its words say so:** `noteref` on the link, or `footnote` and the like on what it leads to, or it is raised (by `sup`, or by `vertical-align` of its own or of what is in it) and is a bare number or sign, or its text is a number in brackets, or `*`, `†`, `‡`.
2. **It leads to a paragraph's beginning** that is not a chapter's title. The way back from a note leads into the middle of a paragraph, so it is a link.

What is shown is the element led to, or the paragraph that begins there, up to 6 KB.

## Style sheets

- **What matters on a page of cells** is little: `font-style`, `font-weight`, `text-align`, `vertical-align`, `text-decoration: line-through`, `list-style: none`, `display: none`, `visibility: hidden`. Everything else is passed over without being understood.
- **The selectors in use** in these six files are names, classes, ids and descendants, and a few that change no text shown here: states of links (`a:hover`), `a[href]`, `:first-line`. `read` knows the first four, with `>` taken for a descendant; a rule with any other is dropped, and so are all rules within `@media` and the other blocks of `@`.
- **A sheet belongs to the documents that name it.** One set of rules for the book would mix those that use one class name for two things.

## Protection

`META-INF/encryption.xml` lists the files that are encrypted, each with an algorithm. **Two algorithms are no protection of the text:** `http://www.idpf.org/2008/embedding` and `http://ns.adobe.com/pdf/enc#RC` turn about the first bytes of fonts, so that they are of no use outside the book. Any other means that the text cannot be read. The kind is named by what lies beside it: `META-INF/license.lcpl` (Readium LCP), `sinf.xml` (Apple), `rights.xml` with `ns.adobe.com/adept` (Adobe) or `kdrm` (Kobo). **These names were tested on files of our own making**, not on books from a shop.

## What it costs

On the host (x86-64, one core): *Pride and Prejudice*, 578 000 letters in 583 KB, opens in 21 ms, its chapters, links and contents found; the others in 1 to 6 ms.

In QEMU x86-64 (TCG, on the same host) a cover of 1482 by 2304 pixels is read, shrunk and shown in 340 ms, a PNG of 1600 by 2400 in 1.3 s; the words of the page are there before them.

200 000 files damaged at random, or made of tags, words and rules as they come, were read without a crash and with every place within the book (on the host, with checks of overflow on; 161 s).
