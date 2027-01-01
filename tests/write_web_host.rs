//! Host tests of web pages read by `write` (258-APP-0353, write/src/web): pages of our own read back to the documents they were
//! made of, what other programs and people write, notes, tables and pictures, encodings, and damaged and hostile pages.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/write_web_host.rs -o <out> && <out>
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;

#[path = "../libmind/src/path.rs"]
mod path;
#[path = "../libmind/src/bmp.rs"]
mod bmp;
#[allow(dead_code)]
#[path = "../libmind/src/gif.rs"]
mod gif;
#[path = "../libmind/src/webp.rs"]
mod webp;
#[path = "../libmind/src/vp8.rs"]
mod vp8;
#[path = "../libmind/src/vp8_tables.rs"]
mod vp8_tables;
#[path = "../libmind/src/vp8l.rs"]
mod vp8l;
#[path = "../libmind/src/exif.rs"]
mod exif;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[path = "../libmind/src/mime.rs"]
mod mime;
#[path = "../libmind/src/picture.rs"]
mod picture;
#[path = "../libmind/src/png.rs"]
mod png;
#[allow(dead_code)]
#[path = "../common/font16.rs"]
mod font16;
#[allow(dead_code)]
#[path = "../libmind/src/faces.rs"]
mod faces;
#[allow(dead_code)]
#[path = "../libmind/src/letters.rs"]
mod letters;
#[allow(dead_code)]
#[path = "../libmind/src/metafile/mod.rs"]
mod metafile;
#[path = "../libmind/src/charset.rs"]
mod charset;
#[path = "../libmind/src/css.rs"]
mod css;
#[path = "../libmind/src/deflate.rs"]
mod deflate;
#[path = "../libmind/src/html.rs"]
mod html;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/numbers.rs"]
mod numbers;
#[path = "../libmind/src/opentype.rs"]
mod opentype;
#[path = "../libmind/src/outline.rs"]
mod outline;
#[path = "../libmind/src/raster.rs"]
mod raster;
#[path = "../libmind/src/voice"]
mod voice { pub mod math; }
#[path = "../libmind/src/cff.rs"]
mod cff;
#[path = "../libmind/src/shape.rs"]
mod shape;
#[path = "../libmind/src/package.rs"]
mod package;
#[path = "../libmind/src/xml.rs"]
mod xml;
#[path = "../libmind/src/zip.rs"]
mod zip;
#[path = "../write/src/attributes.rs"]
mod attributes;
#[path = "../write/src/blocks.rs"]
mod blocks;
#[path = "../write/src/changes.rs"]
mod changes;
#[path = "../write/src/recording.rs"]
mod recording;
#[path = "../write/src/clip.rs"]
mod clip;
#[path = "../write/src/comments.rs"]
mod comments;
#[path = "../write/src/containers.rs"]
mod containers;
#[path = "../write/src/paper.rs"]
mod paper;
#[path = "../write/src/contents.rs"]
mod contents;
#[path = "../write/src/series.rs"]
mod series;
#[path = "../write/src/ends.rs"]
mod ends;
#[path = "../write/src/stops.rs"]
mod stops;
#[path = "../write/src/styles.rs"]
mod styles;
#[path = "../write/src/usual.rs"]
mod usual;
#[path = "../write/src/doc.rs"]
mod doc;
#[path = "../write/src/dots.rs"]
mod dots;
#[path = "../write/src/pictures.rs"]
mod pictures;
#[path = "../write/src/docx/mod.rs"]
mod docx;
#[path = "../write/src/editing.rs"]
mod editing;
#[path = "../write/src/elsewhere.rs"]
mod elsewhere;
#[path = "../write/src/files.rs"]
mod files;
#[path = "../write/src/headings.rs"]
mod headings;
#[path = "../write/src/signs.rs"]
mod signs;
#[path = "../write/src/refers.rs"]
mod refers;
#[path = "../write/src/hypertext.rs"]
mod hypertext;
#[path = "../write/src/inline.rs"]
mod inline;
#[path = "../write/src/layers.rs"]
mod layers;
#[path = "../write/src/odt/mod.rs"]
mod odt;
#[path = "../write/src/office/mod.rs"]
mod office;
#[path = "../write/src/packed.rs"]
mod packed;
#[path = "write_random.rs"]
mod random;
#[path = "../write/src/settled.rs"]
mod settled;
#[path = "../write/src/pose.rs"]
mod pose;
#[path = "../write/src/site.rs"]
mod site;
#[path = "../write/src/tables.rs"]
mod tables;
#[path = "../write/src/web/mod.rs"]
mod web;
#[path = "../write/src/boxes.rs"]
mod boxes;
#[path = "../write/src/figure.rs"]
mod figure;
#[path = "../write/src/sheets.rs"]
mod sheets;
#[path = "../write/src/walls.rs"]
mod walls;
#[path = "../write/src/wire.rs"]
mod wire;
#[path = "../write/src/writing.rs"]
mod writing;

use charset::Charset;
use doc::*;
use hypertext::Html;
use random::*;

fn read(page: &str) -> Document { web::read(page).unwrap() }
fn body(document: &Document) -> String { let body = Html::new(document, false).body(); if body.lines().count() == 1 && body.ends_with(">&nbsp;</p>\n") { String::new() } else { body } }
fn page(document: &Document) -> String { hypertext::page(document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text }

/// Takes paragraphs away; one that is all of an item or a cell becomes an empty one.
fn goes(all: &mut Vec<Paragraph>, which: impl Fn(&Paragraph) -> bool) {
    let mut nth = 0;
    while nth < all.len() {
        if !which(&all[nth]) { nth += 1; continue; }
        let within = all[nth].within.clone();
        let more = |other: Option<usize>| other.and_then(|other| all.get(other)).is_some_and(|other| shared(&other.within, &within) == within.len());
        if within.is_empty() || more(nth.checked_sub(1)) || more(Some(nth + 1)) { all.remove(nth); } else { all[nth] = Paragraph { within, ..Paragraph::default() }; nth += 1; }
    }
}
/// A document as its page shows it.
fn shown(document: &Document) -> Document {
    let clean = changes::clean(document);
    // A page of the web has no heads and feet, and no numbers of pages.
    let mut document = bare(ends::without(&clean, &mut Vec::new()).unwrap_or_else(|| clean.into_owned()));
    let things = document.things.clone();
    let thing = |id: Id| (id as usize).checked_sub(1).and_then(|nth| things.get(nth));
    for thing in &mut document.things {
        match thing {
            Thing::Link { to, title } => { *to = hypertext::plain(to); *title = title.split_whitespace().collect::<Vec<_>>().join(" "); }
            Thing::Image { from, words, title, .. } => { *from = hypertext::plain(from); for one in [words, title] { *one = one.split_whitespace().collect::<Vec<_>>().join(" "); } }
            _ => {}
        }
    }
    goes(&mut document.paragraphs, |p| matches!(p.kind, Kind::Html | Kind::Matter | Kind::Kept));
    // Nothing says there how far heads and feet are from the edges, and the first paper is the document's.
    let bare = |paper: paper::Paper| paper::Paper { ends: paper::ENDS, ..paper };
    document.paper = bare(document.paper);
    for p in &mut document.paragraphs { if let Some(own) = p.page.sheet().copied() { p.page = bare(own).into(); } }
    sheets::settled(&mut document, |a, b| a == b);
    for p in &mut document.paragraphs {
        if p.kind == Kind::Code { p.info = p.info.split_ascii_whitespace().next().unwrap_or("").to_string().into(); p.rich = Rich::plain(if p.text() == "\n" { "" } else { &p.rich.text }); continue; }
        let mut rich = Rich::default();
        for (range, mut look) in p.rich.spans() {
            if look.object != 0 { look.marks &= !CODE; match thing(look.object) { Some(Thing::Note(_)) => look.marks &= !RAISED, Some(Thing::Image { .. }) => {} _ => continue } }
            if !matches!(thing(look.link), Some(Thing::Link { to, .. }) if hypertext::harmless(to) && !matches!(to.as_str(), "" | "#")) { look.link = 0; }
            let look = Look { said: 0, change: 0, face: 0, ..look };
            for c in p.rich.text[range].chars() {
                let c = if c == '\n' { ' ' } else { c };
                let last = rich.text.chars().next_back();
                // The first of several spaces and ends of lines is one.
                if c == HARD { while rich.text.ends_with(' ') { let end = rich.text.len() - 1; rich = rich.part(0..end); } if rich.text.is_empty() || rich.text.ends_with(HARD) { continue; } }
                if c == ' ' && (last.is_none() || matches!(last, Some(' ' | HARD))) { continue; }
                rich.push(c.encode_utf8(&mut [0; 4]), look);
            }
        }
        while rich.text.ends_with([' ', HARD]) { let end = rich.text.char_indices().next_back().unwrap().0; rich = rich.part(0..end); }
        p.rich = rich;
        if p.kind == Kind::Rule { p.align = Align::Own; }
    }
    goes(&mut document.paragraphs, |p| p.text().is_empty() && matches!(p.kind, Kind::Heading(_) | Kind::Title));
    // A note that nothing is said in.
    for id in document.paragraphs.iter().flat_map(|p| &p.rich.runs).map(|run| run.look.object).filter(|&id| matches!(thing(id), Some(Thing::Note(_)))).collect::<std::collections::BTreeSet<Id>>() {
        if !document.paragraphs.iter().any(|p| p.within.first() == Some(&Frame::Note(id))) { document.paragraphs.push(Paragraph { within: vec![Frame::Note(id)], ..Paragraph::body("x") }); }
    }
    // A page's table ends with the last row that a cell begins in.
    let mut rows = std::collections::BTreeMap::new();
    for frame in document.paragraphs.iter().flat_map(|p| &p.within) { if let Frame::Cell(cell) = frame { let last = rows.entry(cell.table).or_insert(0); *last = cell.row.max(*last); } }
    for frame in document.paragraphs.iter_mut().flat_map(|p| &mut p.within) { if let Frame::Cell(cell) = frame { cell.down = u32::from(cell.down).min(rows[&cell.table] - cell.row + 1) as u16; } }
    // How all of a cell stands is said of the cell.
    let all = &mut document.paragraphs;
    for depth in (0..all.iter().map(|p| p.within.len()).max().unwrap_or(0)).rev() {
        for part in all.chunk_by_mut(|a, b| matches!(a.within.get(depth), Some(Frame::Cell(_))) == matches!(b.within.get(depth), Some(Frame::Cell(_)))) { if matches!(part[0].within.get(depth), Some(Frame::Cell(_))) { office::narrowed(part, depth); } }
    }
    // Lists whose page has a `<p>` of its own in an item stand apart, and no others.
    let all = &document.paragraphs;
    let beside = |nth: usize, other: Option<&Paragraph>| other.is_some_and(|other| other.within.len() == all[nth].within.len() && shared(&other.within, &all[nth].within) == other.within.len());
    let near = |nth: usize, body: bool| [nth.checked_sub(1), Some(nth + 1)].into_iter().flatten().any(|other| beside(nth, all.get(other).filter(|p| !body || p.kind == Kind::Body)));
    let deeper = |nth: usize| [nth.checked_sub(1), Some(nth + 1)].into_iter().flatten().any(|other| all.get(other).is_some_and(|p| shared(&p.within, &all[nth].within) == all[nth].within.len()));
    let loose: std::collections::BTreeSet<Id> = (0..all.len()).filter_map(|nth| match all[nth].within.last() { Some(Frame::Item(item)) if all[nth].kind == Kind::Body && all[nth].align == Align::Own && !all[nth].page.on() && all[nth].name.is_empty() && crate::styles::allowed(&all[nth], all[nth].own) == Default::default() && all[nth].stops.is_none() && (item.loose || near(nth, true) || all[nth].text().is_empty()) && (!all[nth].text().is_empty() || deeper(nth)) => Some(item.list), _ => None }).collect();
    for frame in document.paragraphs.iter_mut().flat_map(|p| &mut p.within) { if let Frame::Item(item) = frame { item.loose = loose.contains(&item.list); } }
    // What was between two parts on the same paper may be gone.
    sheets::settled(&mut document, |a, b| a == b);
    document
}

#[test]
fn pages_of_our_own_are_read_back() {
    let bad = |document: &Document| { let shown = shown(document); body(&read(&page(&shown))) != body(&shown) };
    for seed in from_seed()..from_seed() + rounds(400) {
        let document = any(seed);
        if !bad(&document) { continue; }
        let least = shown(&if std::env::var("MIND_WHOLE").is_ok() { document } else { least(document, bad) });
        let (was, read) = (body(&least), body(&read(&page(&least))));
        let at = was.lines().zip(read.lines()).take_while(|(a, b)| a == b).count();
        let part = |text: &str| text.lines().skip(at.saturating_sub(4)).take(9).map(|line| format!(" {line}")).collect::<Vec<_>>().join("\n");
        panic!("seed {seed}, line {at} of {}\nWAS\n{}\nREAD\n{}", was.lines().count(), part(&was), part(&read));
    }
}
/// A list of contents (258-APP-0366) has its lines on a page as links to the headings, and is the list again when the page is read.
#[test]
fn a_list_of_contents_is_links() {
    let text = "---\nwrite: 2\n---\n\n{.contents levels=2}\nAll of *it*\n\n# One & two\n\n[there](#one--two), [and there](#three)\n\n## Part\n\n## Part\n\n### Three\n\n{.contents levels=1 align=center}\n\u{200B}\n".replace('\u{200B}', "x");
    let (document, _) = files::read(text.as_bytes()).unwrap();
    let page = page(&document);
    let list = "<nav class=\"contents\">\n<p><a href=\"#one--two\">One &amp; two</a></p>\n<p style=\"margin-left:3.9mm\"><a href=\"#part\">Part</a></p>\n<p style=\"margin-left:3.9mm\"><a href=\"#part-1\">Part</a></p>\n</nav>\n";
    for part in ["<p class=\"contents\" data-write=\".contents levels=2\">All of <em>it</em></p>\n", list, "<h1 id=\"one--two\">One &amp; two</h1>", "<h2 id=\"part\">Part</h2>\n<h2 id=\"part-1\">Part</h2>\n<h3 id=\"three\">", "<nav class=\"contents\">\n<p><a href=\"#one--two\">One &amp; two</a></p>\n</nav>", "p.contents{"] { assert!(page.contains(part), "{part}\nin\n{page}"); }
    let other = read(&page);
    assert_eq!(self::text(&other), text);
    // Without a list nothing is said of one, and only the headings that a link leads to have a place.
    let plain = self::page(&files::read(b"---\nwrite: 2\n---\n\n# One\n\n## Two\n\n[to](#two)\n").unwrap().0);
    assert!(!plain.contains("contents") && plain.contains("<h1>One</h1>") && plain.contains("<h2 id=\"two\">Two</h2>"), "{plain}");
    // On a page of others such words are what they are there.
    let foreign = read(&page.replace("write", "other"));
    assert!(foreign.paragraphs.iter().all(|p| !matches!(p.kind, Kind::Contents(_))));
}
fn from_seed() -> u64 { std::env::var("MIND_SEED").ok().and_then(|seed| seed.parse().ok()).unwrap_or(0) }

/// A document as a Markdown text.
fn text(document: &Document) -> String { writing::write(document).text }

/// What of a page is kept of what it says of its words, as a Markdown text of `write`'s own; that it is of our own format is left out.
fn seen(page: &str) -> String { let text = text(&read(page)); text.strip_prefix("---\nwrite: 2\n---\n\n").unwrap_or(&text).trim_end().into() }
#[track_caller]
fn all_seen(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases.iter().filter_map(|(page, want)| { let got = seen(page); (got != *want).then(|| format!(" {page}\n READ {got:?}\n WANT {want:?}")) }).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn words_and_their_looks() {
    all_seen(&[
        ("<p>a <b>b <i>c</b> d</i> <u>e</u> <s>f</s>, <ins>g</ins> H<sub>2</sub>O x<sup>2</sup> <code>a  b</code>", "a **b *c*** *d* [e]{.underline} ~~f~~, [g]{.underline} H[2]{.sub}O x[2]{.super} `a b`"),
        // What was not ended goes on, as browsers have it.
        ("<p><b>a<p>b</b> c<p>d", "**a**\n\n**b** c\n\nd"),
        ("<p>one\n   two\t three<br>four<br/>\nfive<p><br>six<br>", "one two three\\\nfour\\\nfive\n\nsix"),
        ("one<br><br>two<div>three</div>four", "one\n\ntwo\n\nthree\n\nfour"),
        ("<p>&lt;b&gt; &copy;&nbsp;&eacute;&#8212;&#x2014;&#146;&amp;amp; R&D &zzz; &notit; &ampx", "\\<b> ©\u{a0}é——’&amp;amp; R&D &zzz; ¬it; &x"),
        ("<p>It\u{92}s <q>said <q>so</q></q>", "It’s “said ‘so’”"),
        ("<html lang=ru><p><q>так <q>и</q></q>", "«так „и“»"),
        ("<p><font color=red>a</font> <font color=\"00ff00\" face=\"Courier New\">b</font> <mark>c</mark> <big>d</big> <tt>e</tt>", "[a]{color=#ff0000} [`b`]{color=#00ff00} [c]{background=#ffff00} d `e`"),
        ("<p><span style='font-weight:700;font-style:italic;color:rgb(0,0,255)'>a</span><span style=\"text-decoration:line-through\">b</span><span style='vertical-align:super'>c</span>", "[***a***]{color=#0000ff}~~b~~[c]{.super}"),
        ("<p><b>a <span style='font-weight:normal'>b</span></b> <i style='font-style:normal'>c</i>", "**a** b c"),
        ("<p><span style='text-transform:uppercase'>a<i style='text-transform:none'>b</i><i style='font-variant:small-caps'>c</i></span> <span style='font-variant-caps:small-caps'>d<b style='text-transform:uppercase'>e</b></span>", "[a]{.caps}*b[c]{.caps .smallcaps}* [&#100;**[e]{.caps}**]{.smallcaps}"),
        // Nothing of the page's design, and nothing that would not be seen on paper.
        ("<body style='color:#333;background:#eee'><p style='font-size:9pt'><span style='color:#fff'>a</span> <a href=x style='color:red;text-decoration:none'>b</a>", "a [b](x)"),
        ("<h1>a <small>b</small></h1><h2 style='font-weight:normal'>c</h2><h7>d</h7>", "# a b\n\n## c\n\nd"),
        ("<h2><a class=anchor href='#a'>#</a> A <a href='#b'>b</a></h2><h2>B<a href=\"#b\">¶</a></h2>", "## A [b](#b)\n\n## B"),
        ("<center>a</center><p align=right>b<p style='text-align:justify'>c<div align=center><p>d<p align=left>e</div>", "{align=center}\na\n\n{align=right}\nb\n\n{align=justify}\nc\n\n{align=center}\nd\n\n{align=left}\ne"),
        ("<p>a<wbr>b&shy;c<!-- no --><script>x = '<p>';</script><style>p{}</style><noscript>d</noscript><template>no</template>", "ab\u{ad}cd"),
        ("<ruby>漢<rp>(</rp><rt>kan</rt><rp>)</rp></ruby>", "漢(kan)"),
        ("<pre>\n a\n<b>b</b>\tc\n</pre><pre><code class='x language-rust'>fn a() {}</code></pre><p style='white-space:pre-wrap'>a  b\nc", "```\n a\nb\tc\n```\n\n```rust\nfn a() {}\n```\n\na  b\\\nc"),
        ("<p hidden>a<p style='display:none'>b<p style='visibility:hidden'>c<p class=sr-only>d<div aria-hidden=true>e</div><details><summary>f</summary>g</details>", "e\n\nf\n\ng"),
        ("<hr>a<hr/><p style='page-break-before:always'>b<p style='break-after:page'>c<p>d", "---\n\na\n\n---\n\n{page-break}\nb\n\nc\n\n{page-break}\nd"),
        ("<p>a <math><semantics><mi>x</mi><annotation encoding='application/x-tex'>x^2</annotation></semantics></math> b <math alttext='y'><mi>z</mi></math>", "a x^2 b y"),
        ("", ""), ("<!DOCTYPE html><html><head><title>t</title></head><body></body></html>", ""), ("plain", "plain"), ("a < b > c <3 </>d<", "a < b > c <3 d\\<"),
    ]);
}

#[test]
fn styles_of_the_page() {
    let page = |sheet: &str, body: &str| seen(&format!("<style>{sheet}</style>{body}"));
    assert_eq!(page(".a{font-weight:bold} #b{font-style:italic} p span.c{color:#c00}", "<p><span class='x a'>a</span> <span id=b>b</span> <span class=c>c</span>"), "**a** *b* [c]{color=#cc0000}");
    assert_eq!(page("p{text-align:center} .off{display:none} .r{text-align:right}", "<p>a<p class=off>b<p class=r>c"), "{align=center}\na\n\n{align=right}\nc");
    assert_eq!(page(".n{page-break-before:always} .k{white-space:pre}", "<p>a<h1 class=n>b</h1><p class=k>c  d"), "a\n\n{page-break}\n# b\n\nc  d");
    // Those for paper only, those of other pages, and broken ones.
    assert_eq!(seen("<style media=print>p{display:none}</style><style media='screen and (max-width:9px)'>p{display:none}</style><link rel=stylesheet href=a.css><p>a"), "a");
    assert_eq!(page("p{ :; color } @x y; .a{font-weight:bold", "<p class=a>a"), "**a**");
}

#[test]
fn lists_and_quotes() {
    all_seen(&[
        ("<ul><li>a<li>b<ul><li>c</ul><li>d</ul>", "- a\n- b\n  - c\n- d"),
        ("<ol start=3><li>a<li>b<li value=9>c<li>d</ol>", "3. a\n4. b\n\n9) c\n10) d"),
        ("<ul><li><p>a<p>b<li><p>c</ul>", "- a\n\n  b\n\n- c"),
        // An inner list that is no item's own is the last one's.
        ("<ul><li>a</li><ul><li>b</li></ul><li>c</li></ul>", "- a\n  - b\n- c"),
        ("<ul><li><input type=checkbox checked>a<li><label><input type=checkbox> b</label></ul>", "- [x] a\n- [ ] b"),
        ("<li>a<li>b", "- a\n\n* b"),
        ("<dl><dt>a<dd>b<dd>c<dt>d<dt>e<dd>f</dl>", "- **a**\n\n  b\n\n  c\n\n- **d**\n\n  **e**\n\n  f"),
        ("<blockquote>a<p>b<blockquote>c</blockquote></blockquote><blockquote>d</blockquote>", "> a\n>\n> b\n>\n> > c\n\n> d"),
        ("<ol><li><h2>a</h2><pre>b</pre><blockquote>c</blockquote></ol>", "1. ## a\n   ```\n   b\n   ```\n   > c"),
        // Word's, by the styles of its paragraphs and by how far they stand from the edge.
        ("<p class=MsoNormal>a<p class=MsoListParagraph style='mso-list:l0 level1 lfo1'>·<span>&nbsp;&nbsp; </span>b<p class=MsoListParagraph style='mso-list:l0 level2 lfo1'>1)<span>&nbsp;&nbsp; </span>c<p style='mso-list:l0 level2 lfo1'>2)&nbsp;d<p class=MsoListParagraph style='mso-list:l0 level1 lfo1'>·&nbsp; e<p>f", "a\n\n- b\n  1. c\n  2. d\n- e\n\nf"),
        ("<p class=MsoListParagraphCxSpFirst style='text-indent:-18pt'>5.&nbsp; a<p class=MsoListParagraphCxSpMiddle style='margin-left:72pt'>a.&nbsp; b<p class=MsoListParagraphCxSpMiddle style='margin-left:72pt'>b.&nbsp; c<p class=MsoListParagraphCxSpLast>6.&nbsp; d<p class=MsoListParagraph>e", "5. a\n\n   1. b\n   2. c\n\n6. d\n\n   e"),
        // Those of Google Docs stand beside those they are in.
        ("<ul class='c1 lst-kix_x-0 start'><li>a</li></ul><ol class='lst-kix_x-1 start' start=1><li>b</li><li>c</li></ol><ul class='lst-kix_x-0'><li>d</li></ul><ul class='lst-kix_y-0'><li>e</li></ul>", "- a\n  1. b\n  2. c\n- d\n\n* e"),
    ]);
}


#[test]
fn tables() {
    // A table that Markdown has signs for, with its columns by their cells.
    all_seen(&[
        ("<table><tr><th>a<th align=right>b<tr><td>1<td align=right>2</table>", "| a | b |\n| --- | ---: |\n| 1 | 2 |"),
        // A head that says nothing stands as its column does, and so does a cell that is not there.
        ("<table><tr><th>a<th>b<tr><td>1<td align=right>2<tr><td>3</table>", "| a | b |\n| --- | ---: |\n| 1 | 2 |\n| 3 |  |"),
        ("<p>x<table><caption>n</caption><thead><tr><td>a</thead><tfoot><tr><td>c</tfoot><tbody><tr><td>b</tbody></table>", "x\n\n{.caption}\nn\n\n| a |\n| --- |\n| b |\n| c |"),
        // One of one cell and one that puts tables beside each other are none.
        ("<table><tr><td><p>a<p>b</table>", "a\n\nb"),
        ("<table role=presentation><tr><td>a<td>b</table>", "a\n\nb"),
        ("<table><tr><td>a<td><table border=1><tr><th>b<tr><td>c</table></table>", "a\n\n| b |\n| --- |\n| c |"),
        ("<pre>a\n<table><tr><th>b<th>c<tr><td>d<td>e</table>f</pre>", "```\na\n```\n\n| b | c |\n| --- | --- |\n| d | e |\n\n```\nf\n```"),
        // Words between the cells stand before it.
        ("<table>x<tr><th>a<th>b</tr>y<tr><td>1<td>2</table>", "x\n\ny\n\n| a | b |\n| --- | --- |\n| 1 | 2 |"),
    ]);
    // Cells over several rows and columns; what says too much of them says as much as there is.
    let grid = |page: &str| read(page).paragraphs.iter().filter_map(|p| if let Some(Frame::Cell(c)) = p.within.first() { Some(format!("{}:{} {}x{}{} {}", c.row, c.column, c.down, c.across, if c.head { "h" } else { "" }, p.text())) } else { None }).collect::<Vec<_>>().join(", ");
    assert_eq!(grid("<table border=1><tr><td rowspan=2>a<td colspan=2>b<tr><td>c<td>d</table>"), "0:0 2x1 a, 0:1 1x2 b, 1:1 1x1 c, 1:2 1x1 d");
    assert_eq!(grid("<table border=1><tr><td rowspan=0>a<td>b<tr><td>c<tr><td>d</table>"), "0:0 3x1 a, 0:1 1x1 b, 1:1 1x1 c, 2:1 1x1 d");
    assert_eq!(grid("<table border=1><tr><td rowspan=99999999999>a<td colspan=-1>b<tr><td colspan=9>c</table>"), "0:0 2x1 a, 0:1 1x1 b, 1:1 1x1 c");
    assert_eq!(grid("<table border=1><tr><th>a<td>b<tr><td>c</table>"), "0:0 1x1 a, 0:1 1x1 b, 1:0 1x1 c, 1:1 1x1 ");
    // The head stands first and the foot last; a second head is none.
    assert_eq!(grid("<table><tfoot><tr><th>f<th>g<tbody><tr><td>b<td>c<thead><tr><td>h<td>i<tbody><tr><td>d<td>e<thead><tr><td>j<td>k</table>"), "0:0 1x1h h, 0:1 1x1h i, 1:0 1x1 b, 1:1 1x1 c, 2:0 1x1 d, 2:1 1x1 e, 3:0 1x1 j, 3:1 1x1 k, 4:0 1x1 f, 4:1 1x1 g");
    assert!(containers::sound(&read(&format!("<table border=1><tr>{}</table>", "<td>a".repeat(3000)))));
}

#[test]
fn links_and_pictures() {
    all_seen(&[
        ("<a href=' b.html ' title=\"t\">a</a> <a href='#x'>c</a> <a href='javascript:x()'>d</a> <a href=''>e</a> <a name=f>f</a>", "[a](b.html \"t\") [c](#x) d e f"),
        ("<a href='#x%20y'>c</a><h2 id='x y'>The Head</h2>", "[c](#the-head)\n\n## The Head"),
        ("<base href='https://a.b/c/d.html'><a href=e>1</a> <a href=/f>2</a> <a href=//g/h>3</a> <a href='?i'>4</a> <a href=../j>5</a><img src=k.png>", "[1](https://a.b/c/e) [2](https://a.b/f) [3](https://g/h) [4](https://a.b/c/d.html?i) [5](https://a.b/j)![](https://a.b/c/k.png)"),
        ("<a href='https://www.google.com/url?q=https://a.b/%3Fc%3Dd&amp;sa=D'>a</a>", "[a](https://a.b/?c=d)"),
        ("<img src=a.png alt='b  c' title=d width='40%'> <img src=a.png width=1> <img alt=e> <img src='a b.png'>", "![b c](a.png \"d\"){width=40%} e ![](<a b.png>)"),
        ("<img src='data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7' data-src=a.png>", "![](a.png)"),
        ("<figure><a href=b><img src=a.png></a><figcaption>c</figcaption></figure>", "[![](a.png)](b)\n\n{.caption}\nc"),
        // Beside the words (258-APP-0371): said by the style, by a page of old, or by a name that many pages have for it.
        ("<img src=a.png style='float:left'>1<img src=a.png style='Float: Right; float:none'>2<img src=a.png align=RIGHT>3<img src=a.png align=middle>4", "![](a.png){align=left}1![](a.png)2![](a.png){align=right}3![](a.png)4"),
        ("<img src=a.png class='x alignright' width='30%'>1<img src=a.png class='float-left'>2<img src=a.png class=alignright style='float:left'>3<img src=a.png class=aligncenter>4", "![](a.png){align=right width=30%}1![](a.png){align=left}2![](a.png){align=left}3![](a.png)4"),
        ("<picture><source srcset=b.webp><img src=a.png></picture><video src=c><p>d</video><svg><title>e</title></svg>", "![](a.png)"),
    ]);
    // One within the page becomes one of the document's own, once.
    let dots = |wide: u32| { let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec(); png.extend(wide.to_be_bytes()); png.extend([0, 0, 0, 9, 8, 2, 0, 0, 0]); png };
    let within = |wide: u32| format!("data:image/png;base64,{}", mime::base64_encode(&dots(wide)));
    let page = format!("<img src='{0}' width=300><img src='{0}'><img src='{1}' style='width:96px'><img src=picture-1.png width=96><img src='data:image/png;base64,{2}' alt=x><img src=none.png width=960>", within(300), within(960), "AAAA".repeat(300));
    let mut document = read(&page);
    assert_eq!(text(&document).lines().last().unwrap(), "![](picture-2.png)![](picture-2.png)![](picture-3.png)![](picture-1.png)x![](none.png)");
    assert_eq!(document.source.beside, [(String::from("pictures of a kind that is not known here"), 1)]);
    assert!(document.source.album.values().all(|taken| taken.brought) && document.source.picture("picture-3.png", usize::MAX) == Some(dots(960)));
    // It is as wide as the page says, of the text's width, unless that is its own.
    web::sized(&mut document, &|from, most| (from == "picture-1.png").then(|| { let mut bytes = dots(48); bytes.truncate(most); bytes }));
    let widths: Vec<u8> = document.things.iter().filter_map(|thing| match thing { Thing::Image { width, .. } => Some(*width), _ => None }).collect();
    assert_eq!((widths, document.originals.len()), (vec![0, 0, 15, 15, 100], 0));
}

#[test]
fn notes_of_other_programs() {
    let want = "One[^1] two[^2].\n\n[^1]: First *note*.\n\n[^2]: Second.";
    let pandoc = "<p>One<a href=\"#fn1\" class=\"footnote-ref\" id=\"fnref1\" role=\"doc-noteref\"><sup>1</sup></a> two<a href=\"#fn2\" class=\"footnote-ref\" id=\"fnref2\" role=\"doc-noteref\"><sup>2</sup></a>.</p><section id=\"footnotes\" class=\"footnotes footnotes-end-of-document\" role=\"doc-endnotes\"><hr /><ol><li id=\"fn1\"><p>First <em>note</em>.<a href=\"#fnref1\" class=\"footnote-back\" role=\"doc-backlink\">↩︎</a></p></li><li id=\"fn2\"><p>Second.<a href=\"#fnref2\" class=\"footnote-back\" role=\"doc-backlink\">↩︎</a></p></li></ol></section>";
    let github = "<p>One<sup><a href=\"#user-content-fn-a\" id=\"user-content-fnref-a\" data-footnote-ref>1</a></sup> two<sup><a href=\"#user-content-fn-b\" id=\"user-content-fnref-b\" data-footnote-ref>2</a></sup>.</p><section data-footnotes class=\"footnotes\"><h2 id=\"footnote-label\" class=\"sr-only\">Footnotes</h2><ol><li id=\"user-content-fn-a\"><p>First <em>note</em>. <a href=\"#user-content-fnref-a\" data-footnote-backref class=\"data-footnote-backref\"><g-emoji>↩</g-emoji></a></p></li><li id=\"user-content-fn-b\"><p>Second. <a href=\"#user-content-fnref-b\" data-footnote-backref>↩</a></p></li></ol></section>";
    let word = "<p class=MsoNormal>One<a href=\"#_ftn1\" name=\"_ftnref1\" title=\"\"><span class=MsoFootnoteReference><span style='font-size:11pt'>[1]</span></span></a> two<a href=\"#_ftn2\" name=\"_ftnref2\"><span class=MsoFootnoteReference>[2]</span></a>.</p><div><br clear=all><hr align=left size=1 width=\"33%\"><div id=ftn1><p class=MsoFootnoteText><a href=\"#_ftnref1\" name=\"_ftn1\"><span class=MsoFootnoteReference>[1]</span></a> First <i>note</i>.</p></div><div id=ftn2><p class=MsoFootnoteText><a href=\"#_ftnref2\" name=\"_ftn2\"><span class=MsoFootnoteReference>[2]</span></a> Second.</p></div></div>";
    let office = "<p>One<a class=\"sdfootnoteanc\" name=\"sdfootnote1anc\" href=\"#sdfootnote1sym\"><sup>1</sup></a> two<a class=\"sdfootnoteanc\" name=\"sdfootnote2anc\" href=\"#sdfootnote2sym\"><sup>2</sup></a>.</p><div id=\"sdfootnote1\"><p class=\"sdfootnote-western\"><a class=\"sdfootnotesym\" name=\"sdfootnote1sym\" href=\"#sdfootnote1anc\">1</a>First <i>note</i>.</p></div><div id=\"sdfootnote2\"><p class=\"sdfootnote-western\"><a class=\"sdfootnotesym\" name=\"sdfootnote2sym\" href=\"#sdfootnote2anc\">2</a>Second.</p></div>";
    let docs = "<p>One<sup><a href=\"#ftnt1\" id=\"ftnt_ref1\">[1]</a></sup> two<sup><a href=\"#ftnt2\" id=\"ftnt_ref2\">[2]</a></sup>.</p><hr><div><p><a href=\"#ftnt_ref1\" id=\"ftnt1\">[1]</a><span>&nbsp;First </span><span style='font-style:italic'>note</span><span>.</span></p></div><div><p><a href=\"#ftnt_ref2\" id=\"ftnt2\">[2]</a><span>&nbsp;Second.</span></p></div>";
    for (who, page) in [("pandoc", pandoc), ("GitHub", github), ("Word", word), ("LibreOffice", office), ("Google Docs", docs)] { assert_eq!(seen(page), want, "{who}"); }
    // A list of contents has no notes, and what nothing leads back from is none.
    assert_eq!(seen("<ul><li><a href='#a'>A</a></ul><h2 id=a>A</h2><p>b <a href='#c'>c</a><p id=c>d"), "- [A](#a)\n\n## A\n\nb c\n\nd");
}

#[test]
fn encodings_of_pages() {
    let bytes = |charset: Charset, page: &str| { let mut out = Vec::new(); for c in page.chars() { if c.is_ascii() { out.push(c as u8); } else { out.push((0x80..=0xFF).find(|&byte| charset.letter(byte) == Some(c)).unwrap()); } } out };
    let as_read = |bytes: &[u8]| { let (text, charset) = web::text(bytes); (seen(&text), charset) };
    let said = |name: &str, words: &str| format!("<!DOCTYPE html><html><head><title>x</title><meta charset=\"{name}\"></head><body><p>{words}</p>");
    for (charset, name) in [(Charset::Windows1251, "windows-1251"), (Charset::Koi8R, "koi8-r"), (Charset::Cp866, "IBM866")] { assert_eq!(as_read(&bytes(charset, &said(name, "Привет"))), ("Привет".into(), Some(charset)), "{name}"); }
    assert_eq!(as_read(&bytes(Charset::Windows1252, "<meta http-equiv=Content-Type content='text/html; charset=iso-8859-1'><p>Größe “é”")), ("Größe “é”".into(), Some(Charset::Windows1252)));
    assert_eq!(as_read(&bytes(Charset::Koi8R, "<?xml version='1.0' encoding='koi8-r'?><html><body><p>Да")), ("Да".into(), Some(Charset::Koi8R)));
    // What is UTF-8 is that, whatever it says; without a word of it the letters say it.
    assert_eq!(as_read(said("windows-1251", "Привет").as_bytes()), ("Привет".into(), None));
    assert_eq!(as_read(&bytes(Charset::Windows1251, "<html><p>Привет, мир! Это обычный текст.")), ("Привет, мир! Это обычный текст.".into(), Some(Charset::Windows1251)));
    let wide: Vec<u8> = "\u{FEFF}<html><p>Привет".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(as_read(&wide), ("Привет".into(), Some(Charset::Utf16Le)));

    // What is a page, by its first bytes and by its name.
    for page in ["<!DOCTYPE html>", " \n<!-- a --><HTML lang=en>", "\u{FEFF}<?xml version=\"1.0\"?>\n<!doctype HTML PUBLIC 'x'><html>", "<html>"] { assert!(web::is(page.as_bytes()), "{page}"); }
    for other in ["", "<p>a", "# a\n<html>", "<htmlx>", "<!-- <html>", "<!DOCTYPE svg>", "<?xml version='1.0'?><FictionBook>"] { assert!(!web::is(other.as_bytes()), "{other}"); }
    use files::Named;
    assert_eq!(["a.HTM", "b/a.xhtml", "a.md", "a.txt", "html"].map(Named::of), [Named::Page, Named::Page, Named::Markdown, Named::Nothing, Named::Nothing]);
    let shown = |bytes: &[u8], named: Named| files::read_named(bytes, named).map(|(document, _)| (document.source.page, text(&document).trim_start_matches("---\nwrite: 2\n---\n\n").into()));
    assert_eq!(shown(b"<p>a</p>", Named::Page).unwrap(), (true, String::from("a\n")));
    assert_eq!(shown(b"<html><p>a", Named::Nothing).unwrap(), (true, "a\n".into()));
    assert_eq!(shown(b"<html><p>a", Named::Markdown).unwrap(), (false, "<html><p>a\n".into()));
    assert_eq!(shown(b"<p>a\0", Named::Page).unwrap_err(), "this is not a text: it has zero bytes");
    assert_eq!(shown(b"%PDF-1.7", Named::Page).unwrap_err(), "this is a PDF file: `read` shows those");
    assert!(files::limit(b"<htm", "a.html") > files::LIMIT && files::limit(b"<htm", "a.md") == files::LIMIT);
    let told = |bytes: &[u8]| { let (document, charset) = files::read_named(bytes, Named::Page).unwrap(); files::told(&document, charset) };
    assert_eq!(told(b"a"), "A web page, which stays as it is: F4 saves a document");
    assert_eq!(told(b"<meta charset=windows-1251>\xCF<button>a</button><button>b</button><svg/>"), "A web page in Windows-1251, which stays as it is: F4 saves a document. Not in it: controls of forms (2), drawings");
}

#[test]
fn its_reader_gives_it_whole() {
    let (rounds, first) = (rounds(300), std::env::var("MIND_SEED").ok().and_then(|seed| seed.parse().ok()).unwrap_or(0));
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAIAAAACUFjqAAAAEklEQVR4nGP8z4APMOGVHbHSAEEsAROxCnMTAAAAAElFTkSuQmCC";
    let page = format!("<!DOCTYPE html><p>a <img src='data:image/png;base64,{png}'> b<svg></svg><p>Привет <img src='data:image/bmp,BM' alt=c>");
    let read = files::read_named(page.as_bytes(), files::Named::Page);
    let sent = wire::put(&read);
    let (document, charset) = read.unwrap();
    let (taken, other) = wire::take(&sent).unwrap();
    assert!(taken.same(&document) && other == charset && taken.source.page && taken.source.album == document.source.album && taken.source.album.len() == 1 && taken.source.beside == document.source.beside);
    // Whatever comes instead is no document or a sound one.
    let mut taken = 0;
    for seed in first..first + rounds {
        let mut dice = Dice(seed ^ 0x5EED);
        let mut bytes = sent.clone();
        for _ in 0..1 + dice.roll(4) { let at = dice.roll(bytes.len()); match dice.roll(3) { 0 => bytes[at] = dice.roll(256) as u8, 1 => bytes.truncate(at.max(1)), _ => bytes.insert(at, dice.roll(256) as u8) } }
        if let Ok((document, _)) = wire::take(&bytes) { taken += 1; assert!(containers::sound(&document) && document.source.album.values().all(|taken| taken.bytes.as_ref().is_some_and(|bytes| pictures::kind(bytes).is_some())), "seed {seed}"); let _ = page_of(&document); }
    }
    println!("{taken} of {rounds} taken");
}
fn page_of(document: &Document) -> String { page(document) }

/// Pages made to break their reader take no more time than others, and give sound documents.
#[test]
fn hostile_pages() {
    let size = std::env::var("MIND_SIZE").ok().and_then(|size| size.parse().ok()).unwrap_or(200_000);
    let many = |text: &str| text.repeat(size / text.len());
    let pages = [
        many("<div>"), many("<b>"), many("<b><p>"), many("<i><b><a href=x><u>"), many("<ul><li>"), many("<ol>"), many("<blockquote>"), many("<table><tr><td>"), many("<table>"), many("<td>"), many("<dl><dt>"), many("<pre>"), many("<svg>"), many("<math><svg>"),
        many("</p>"), many("</b></i>"), many("<"), many("<a "), many("<a b='"), many("&"), many("&#"), many("<!--"), many("<!"), many("<?"), many("<script>"), many("<style>"), many("<title>"), many("<select><option>"), many("<ruby><rt>"), many("<q>"), many("<br>"), many("<hr>"), many("<img src=a>"), many("<img src=data:,>"),
        format!("<table border=1>{}</table>", many("<tr><td rowspan=65534 colspan=1000>")), format!("<table border=1>{}</table>", many("<tr><td rowspan=0>a<td colspan=65534>b")), many("<table border=1><tr><td>a<td>b</table>"),
        format!("<p {}>", many("a=b ")), format!("<p class='{}'>a", many("a ")), format!("<style>{}</style>{}", many("a b c d e f g h{color:red}"), many("<a><b>x")), format!("<style>{}", many("{")), format!("<style>{}</style>", many("@media x{")),
        format!("{}<ol>{}</ol>", many("<a href=#a>1</a>"), many("<li id=a>b")), many("<a href=#a id=a>1</a>"), many("<p id=a><a href=#b>1</a><p id=b><a href=#a>1</a>"), many("<li class='footnotes'><a href='#x' role=doc-noteref>1</a>"),
        many("<p style='mso-list:l0 level9 lfo1'>1.&nbsp;a"), many("<ul class='lst-kix_a-9'><li>a</ul>"), format!("<img src='data:image/png;base64,{}'>", many("iVBORw0KGgo")), many("a\u{A0}"), many("\u{200B}"), many(" "), many("\n"),
    ];
    for page in pages {
        let head = &page[..page.char_indices().nth(40).unwrap().0];
        // Other work on the machine disturbs one run, not each of three.
        let (mut document, mut took) = (None, std::time::Duration::MAX);
        for _ in 0..3 {
            let since = std::time::Instant::now();
            document = Some(web::read(&page));
            took = since.elapsed();
            if took.as_millis() < 5000 { break; }
        }
        assert!(size > 200_000 || took.as_millis() < 5000, "{head}: {took:?}");
        if let Some(Ok(document)) = document { assert!(containers::sound(&document), "{head}"); }
        println!(" {head:?} {took:?}");
    }
}

/// Pages cut and mixed at random give sound documents that are read again as they were.
#[test]
fn broken_pages() {
    let (rounds, first) = (rounds(300), std::env::var("MIND_SEED").ok().and_then(|seed| seed.parse().ok()).unwrap_or(0));
    const TAGS: &str = "p div span b i u s a em strong code sub sup font mark q center h1 h2 ul ol li dl dt dd blockquote pre table caption thead tbody tfoot tr td th br hr img input svg math select button section figure figcaption ruby rt details noscript style script";
    const SAYS: [&str; 18] = [" id=a", " id=b", " href=#a", " href=#b", " href=x", " class='MsoListParagraph'", " style='mso-list:l0 level2 lfo1'", " class=lst-kix_a-1", " rowspan=2", " colspan=3", " rowspan=0", " align=right", " style='display:none'", " style='font-weight:bold;page-break-before:always'", " style='white-space:pre'", " start=4", " role=doc-noteref", " type=checkbox"];
    let tags: Vec<&str> = TAGS.split(' ').collect();
    for seed in first..first + rounds {
        let mut dice = Dice(seed ^ 0xB0B);
        let mut page = String::new();
        for _ in 0..dice.roll(60) {
            match dice.roll(8) {
                0..=3 => { page += "<"; page += tags[dice.roll(tags.len())]; for _ in 0..dice.roll(3) { page += SAYS[dice.roll(SAYS.len())]; } page += ">"; }
                4 | 5 => { page += "</"; page += tags[dice.roll(tags.len())]; page += ">"; }
                6 => page += ["a", " ", "1.&nbsp;b", "·&nbsp; c", "\n", "[1]", "&amp;", "↩"][dice.roll(8)],
                _ => { page += "w"; page += &dice.roll(99).to_string(); page += " "; }
            }
        }
        if dice.roll(4) == 0 && page.contains('<') { page = broken(&mut dice, &page); }
        let document = read(&page);
        assert!(containers::sound(&document) && document.paragraphs.iter().all(|p| p.origin.is_none()), "seed {seed}: {page}");
        let written = body(&shown(&document));
        let again = body(&shown(&read(&self::page(&shown(&document)))));
        assert!(written == again, "seed {seed}: {page}\n WAS\n{written}\n READ\n{again}");
    }
}

/// The pages of the CommonMark specification's examples: MIND_COMMONMARK names its spec.json, which is not in the repository.
#[test]
#[ignore]
fn pages_of_commonmark() {
    let show = std::env::var("MIND_SHOW").unwrap_or_default();
    let mut wrong = Vec::new();
    for (number, _, page) in examples() {
        let read = body(&read(&page));
        if flat(&read) == flat(&page) { continue; }
        wrong.push(number);
        if show == "all" || show.split(',').any(|n| n == number.to_string()) { println!("EXAMPLE {number}\n{page}\nREAD\n{read}\n"); }
    }
    // Those with tags of HTML in their texts, links that lead nowhere, and words of one space.
    println!("{} are read otherwise: {wrong:?}", wrong.len());
    assert_eq!(wrong.len(), 72);
}

/// Pages of real files read (MIND_FILES names a list of them) and written again as our own (into the directory MIND_TO).
#[test]
#[ignore]
fn files_are_read() {
    let to = std::env::var("MIND_TO").ok();
    let (mut count, mut wrong) = (0, 0);
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").expect("MIND_FILES names a list of files")).unwrap().lines().enumerate() {
        let Ok(bytes) = std::fs::read(path) else { println!("{path}: not there"); continue };
        let since = std::time::Instant::now();
        let (text, charset) = web::text(&bytes);
        let document = match web::read(&text) { Ok(document) => document, Err(why) => { println!("{path}: {why}"); continue } };
        let time = since.elapsed().as_millis();
        count += 1;
        let written = page(&document);
        if !containers::sound(&document) || body(&read(&page(&shown(&document)))) != body(&shown(&document)) { wrong += 1; println!("{path}: NOT THE SAME AGAIN, or not sound"); }
        println!("{nth} {path}: {} bytes, {time} ms, {} paragraphs, {:?} {:?}", bytes.len(), document.paragraphs.len(), charset.map(|charset| charset.name()), document.source.beside);
        if let Some(to) = &to { std::fs::write(format!("{to}/{nth:05}.html"), written).unwrap(); }
    }
    println!("{count} read, {wrong} wrong");
}

/// What a page of a file is read as; a page made of a Markdown text goes into the file MIND_TO.
#[test]
#[ignore]
fn turned() {
    let path = std::env::var("MIND_FILE").expect("MIND_FILE names a page");
    let bytes = std::fs::read(&path).unwrap();
    if path.ends_with(".md") {
        let document = blocks::read(core::str::from_utf8(&bytes).unwrap()).unwrap();
        let size = |from: &str| crate::pictures::size(&std::fs::read(std::path::Path::new(&path).parent()?.join(from)).ok()?);
        return std::fs::write(std::env::var("MIND_TO").unwrap(), hypertext::page(&document, "a", &|from| from.into(), &size, hypertext::BARE).text).unwrap();
    }
    let document = read(&web::text(&bytes).0);
    println!("{}\n\n{}\n{:?} {:?}", all(&document).join("\n"), text(&document), document.source.beside, document.source.album.keys());
    if !containers::sound(&document) { println!("NOT SOUND"); }
    if body(&shown(&document)) != body(&shown(&read(&page(&shown(&document))))) { println!("NOT THE SAME AGAIN"); }
}

#[test]
#[ignore]
fn seeded() { let document = any(from_seed()); println!("{}\n\nCLEAN\n{}\n\nSHOWN\n{}", all(&document).join("\n"), all(&changes::clean(&document)).join("\n"), all(&shown(&document)).join("\n")); }
