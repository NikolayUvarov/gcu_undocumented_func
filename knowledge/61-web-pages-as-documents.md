# Web pages read as documents

What [258-APP-0353](../issues-done/258-APP-0353-web-pages-opened.done) learned while teaching the document editor `write` to open web pages (`write/src/web`). What becomes of a page there: [docs/write/web.md](../docs/write/web.md).

**Sources:** the [HTML standard](https://html.spec.whatwg.org/multipage/parsing.html) (WHATWG, 13.2) and the [Encoding standard](https://encoding.spec.whatwg.org/), read on 2026-12-26; pages made by pandoc 3.1.3 and LibreOffice 24.2.7 here. Pages of Word, Google Docs and GitHub were not made by those programs here: samples in their manner, written by hand from published pages and knowledge of them, stand in the tests. That is weaker evidence.

**Pages read for it,** none of them in the repository:
- 712: 20 public ones (Wikipedia, MDN, W3C, RFC 2616 and 9110, Project Gutenberg, PostgreSQL, SQLite, Python and Rust documentation, two personal sites, lib.ru), the Declaration of Human Rights in 532 translations, documentation of npm, Go, Rust and Debian packages, the EPUB specifications;
- 4214: this repository's Markdown texts, turned into pages by pandoc and by `write`.

Compared with lxml 6.1.3 as rows of words: all 4214 the same, and 703 of the 712. Of the other nine, lib.ru's page is in KOI8-R, which lxml takes for Latin-1. The rest lack the numbers of their notes, which are the document's own now, and what their styles hide.

## Tags nobody ended

- **An end tag may be left out** for `li`, `p`, `td`, `tr`, `dt`, `dd`, `option` and others, and pages use that. Each start tag has its list of what it ends and of what it cannot reach past: an `li` ends the last `li`, but not past the `ul` it stands in. That much of the standard's rules gives the right text for all pages above. The rest (foster parents, the adoption agency) was replaced by two rules: words straight in a table stand before it, and the look of a `<b>` that was not ended goes on past its block.
- **A `pre` that is not ended** takes the page's rest in, tables too. What stands in it must still end by its own tags: a table there whose cells never ended became two tables with one name. Random damage found that after 43 840 pages.
- **Drawings within the page** (`svg`) have tags of their own, `title` and `style` among them. A `p` or a `div` within one says that it was not ended (13.2.6.5).
- **A head may stand below its table's body,** and a foot above it: browsers draw both where they belong.

## Notes

HTML has no notes. Every program writes a link to the note and a link back, and little else is the same:

| Written by | The sign | The note |
|---|---|---|
| pandoc | `a.footnote-ref`, `role="doc-noteref"` | `li` in a `section` or `aside`, with `a.footnote-back` ↩ |
| GitHub | `sup > a[data-footnote-ref]` | `li` in `section[data-footnotes]`, one arrow back for each sign |
| LibreOffice | `a.sdfootnoteanc` | `div#sdfootnote1 > p`, begun by its number, which leads back |
| Word | `a[href="#_ftn1"]` around spans | `div#ftn1 > p`, begun by `[1]`, which leads back |
| Google Docs | `sup > a[href="#ftnt1"]` | a `div` with a `p`, begun by `[1]`, which leads back |
| Wikipedia | `sup.reference > a` | `li` in `ol.references`, begun by `^` with links back |

What holds for all of them: **the sign leads to a place whose words lead back to it.** So notes are found by that, and not by names. The first sign gives the note its place, others name it again.

## Lists that are not lists

- **Word** writes an item as a paragraph with its sign in the words, in a font of its own and followed by no-break spaces: `<p class=MsoListParagraph style='mso-list:l0 level2 lfo1'>·&nbsp;&nbsp;…`. In a "filtered" page `mso-list` is gone, and only the paragraph's margin says how deep it stands.
- **Google Docs** ends the outer list before an inner one begins. The list's classes, `lst-kix_abc-1`, end with the level, and the outer list goes on afterwards as a new `ol` with `start`.
- Its links go through `https://www.google.com/url?q=…&sa=D…`, with the address in percent signs.

## Styles

- **`display: none` matters.** Menus, words for screen readers and the second copy of a formula would otherwise be in the text.
- **A colour alone says little.** White words are readable only on the ground they were written for, and a sheet's colour for links is no wish of the author's about these words. Both are left out.
- **What a sheet says for one kind of screen** (`@media`) is passed over as a whole, and so is a `style` element whose `media` asks for a size: a narrow screen's rules hide half of a page.

- **A picture that is turned and cut** (2026-12-31, [000-APP-0386](../issues-done/000-APP-0386-pictures-stretched-cut-mirrored-and-turned.done)) needs an element around it for its room: `transform` and `clip-path` change how an `img` is drawn, and the words stand as if they did not.
  In a `span` with `display:inline-block`, a `width` in percent and an `aspect-ratio`, the picture has `position:absolute` and all its lengths in percent, and `transform-origin` in the middle of what is left of it. Looked at in Chromium.

## Encodings

- **`iso-8859-1`, `latin1` and `us-ascii` mean Windows-1252** in browsers, as the Encoding standard has it, and pages use its quotes and dashes under those names. Five of its bytes stand for nothing and are control signs then.
- **A page that is UTF-8 is that, whatever it says:** the name is often left from an earlier life of the page.
- Windows-1252 is not guessed from the bytes: nothing tells it from the others by the letters' worth in Russian, which is what the guess goes by ([42](42-reading-plain-texts.md)).

## Time

Pages of one repeated tag or sign, 50 kinds, at 200 000 bytes and at ten times that:

- **What was quadratic:** the paragraph copied for each picture in it (200 KB took 1.4 s, now 9 ms); a `select` in a `select`, passed over by looking for its end each time (0.7 s, now 36 ms).
- **Now** the slowest takes 0.34 s at 200 KB and 3.6 s at 2 MB on the host (x86-64, one core, `rustc -O`). The 4214 pages, 56 MB, take 6.8 s, read twice each and written twice; the 712, 66 MB, 4.0 s.
- **Bounds are needed on depth,** not only on size: elements, containers and looks of words in one another each have one, and what is deeper belongs to the last one.
