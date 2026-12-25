//! Host tests of `write`'s documents and their files (write/src, 258-APP-0338): Markdown read as CommonMark 0.31.2 says, with
//! tables, ticked items and footnotes, and what our own files add; the document written and read again; what was not changed
//! left byte for byte; HTML; and damaged and hostile files.
//! The examples of the specification are not in the repository: MIND_COMMONMARK names its spec.json for the ignored test.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/write_host.rs -o <out> && <out>
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;

#[path = "../libmind/src/html.rs"]
mod html;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/opentype.rs"]
mod opentype;
#[path = "../libmind/src/cff.rs"]
mod cff;
#[path = "../libmind/src/shape.rs"]
mod shape;
#[path = "../libmind/src/json.rs"]
mod json;
#[path = "../write/src/attributes.rs"]
mod attributes;
#[path = "../write/src/blocks.rs"]
mod blocks;
#[path = "../write/src/clip.rs"]
mod clip;
#[path = "../write/src/containers.rs"]
mod containers;
#[path = "../write/src/doc.rs"]
mod doc;
#[path = "../write/src/editing.rs"]
mod editing;
#[path = "../write/src/hypertext.rs"]
mod hypertext;
#[path = "../write/src/inline.rs"]
mod inline;
#[path = "../write/src/layers.rs"]
mod layers;
#[path = "../write/src/packed.rs"]
mod packed;
#[path = "../write/src/settled.rs"]
mod settled;
#[path = "../write/src/tables.rs"]
mod tables;
#[path = "../write/src/writing.rs"]
mod writing;

use containers::List;
use doc::*;
use editing::{Done, Editor, Place};
use hypertext::Html;
use tables::Cells;

fn read(text: &str) -> Document { blocks::read(text).unwrap() }
fn body(text: &str) -> String { Html::new(&read(text), true).body() }

/// A page as what its characters stand in: the tags of blocks, and each character with the looks it has.
fn flat(page: &str) -> Vec<String> {
    const INLINE: [&str; 7] = ["em", "strong", "code", "a", "del", "sup", "span"];
    let (mut out, mut open, mut at, mut pre) = (Vec::<String>::new(), Vec::<(String, String)>::new(), 0, 0);
    let mut space = false;
    while at < page.len() {
        let rest = &page[at..];
        if let Some(end) = rest.find('>').map(|end| end + 1).filter(|_| rest.starts_with('<')) {
            let tag = &rest[..end];
            let name: String = tag[1..].trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            at += end;
            if INLINE.contains(&name.as_str()) && !(name == "code" && pre > 0) {
                if tag.starts_with("</") { if let Some(nth) = open.iter().rposition(|(other, _)| *other == name) { open.remove(nth); } } else { open.push((name, tag.to_string())); }
                continue;
            }
            if name == "pre" { if tag.starts_with("</") { pre -= i32::from(pre > 0); } else { pre += 1; } }
            space = false;
            if name == "img" { let mut looks: Vec<String> = open.iter().map(|(_, tag)| tag.clone()).collect(); looks.sort(); looks.dedup(); out.push(format!("{tag} {looks:?}")); } else { while out.last().is_some_and(|last| last.starts_with(" ") && pre == 0) { out.pop(); } out.push(tag.to_string()); }
            continue;
        }
        let c = rest.chars().next().unwrap();
        at += c.len_utf8();
        let mut looks: Vec<String> = open.iter().map(|(_, tag)| tag.clone()).collect();
        looks.sort();
        looks.dedup();
        if c.is_ascii_whitespace() && pre == 0 { if !space && out.last().is_some_and(|last| !last.starts_with('<') || last.starts_with("<img")) { space = true; out.push(" ".into()); } continue; }
        space = false;
        out.push(format!("{c}{looks:?}"));
    }
    while out.last().is_some_and(|last| last.starts_with(' ')) { out.pop(); }
    out
}

fn same(markdown: &str, page: &str) { assert_eq!(flat(&body(markdown)), flat(page), "{markdown:?}\n{}", body(markdown)); }

#[test]
fn markdown_is_read_as_its_specification_says() {
    same("Two\nlines  \nand a third\\\nof *them*", "<p>Two lines<br />and a third<br />of <em>them</em></p>");
    same("**strong *both* strong** __too__ snake_case_name 2*3*4", "<p><strong>strong <em>both</em> strong</strong> <strong>too</strong> snake_case_name 2<em>3</em>4</p>");
    same("слово**во**слово \"_так_\" *не *так", "<p>слово<strong>во</strong>слово &quot;<em>так</em>&quot; *не *так</p>");
    same("``a ` b`` `  ` `*c*`", "<p><code>a ` b</code> <code>  </code> <code>*c*</code></p>");
    same("~~gone~~ and ~so~, ~~~not~~~ and a~b", "<p><del>gone</del> and <del>so</del>, ~~~not~~~ and a~b</p>");
    same("&copy; &#1071; &nothing; \\& \\a", "<p>© Я &amp;nothing; &amp; \\a</p>");
    same("# One\n\nTwo\n===\n\nThree\n---\n###### Six ##\n#seven", "<h1>One</h1><h1>Two</h1><h2>Three</h2><h6>Six</h6><p>#seven</p>");
    same("a\n***\n    not code\n\n    code\n\n    more\n", "<p>a</p><hr /><pre><code>not code\n\ncode\n\nmore\n</code></pre>");
    same("~~~rust x\nlet a = 1 < 2;\n\n```\n~~~\n", "<pre><code class=\"language-rust\">let a = 1 &lt; 2;\n\n```\n</code></pre>");
    same("> one\ntwo\n> > three\n\nfour", "<blockquote><p>one two</p><blockquote><p>three</p></blockquote></blockquote><p>four</p>");
    same("- a\n- b\n  1. c\n\n     d\n- e\n+ f", "<ul><li>a</li><li>b<ol><li><p>c</p><p>d</p></li></ol></li><li>e</li></ul><ul><li>f</li></ul>");
    same("7) a\n8) b\n\n9. c", "<ol start=\"7\"><li>a</li><li>b</li></ol><ol start=\"9\"><li>c</li></ol>");
    same("- [x] done\n- [ ] to do\n- [y] no", "<ul><li><input type=\"checkbox\" checked disabled /> done</li><li><input type=\"checkbox\" disabled /> to do</li><li>[y] no</li></ul>");
    same("[a *b*](<x y> 'said') ![p](q.png) <http://a.b/c> <me@a.b>", "<p><a href=\"x%20y\" title=\"said\">a <em>b</em></a> <img src=\"q.png\" alt=\"p\" /> <a href=\"http://a.b/c\">http://a.b/c</a> <a href=\"mailto:me@a.b\">me@a.b</a></p>");
    same("[one][Two] [two] [three]\n\n[TWO]: /t (word)\n[two]: /not\n", "<p><a href=\"/t\" title=\"word\">one</a> <a href=\"/t\" title=\"word\">two</a> [three]</p>");
    same("a <b class='x'>b</b> <!-- c -->\n\n<div>\n*raw*\n\n*not*", "<p>a <b class='x'>b</b> <!-- c --></p><div>*raw*<p><em>not</em></p>");
}

#[test]
fn tables_and_notes_are_read() {
    same("a | b | c\n:-- | :-: | --:\n1 | `x\\|y` |\n2 | 3 | 4 | 5\n\nd", "<table><thead><tr><th style=\"text-align:left\">a</th><th style=\"text-align:center\">b</th><th style=\"text-align:right\">c</th></tr></thead><tbody><tr><td style=\"text-align:left\">1</td><td style=\"text-align:center\"><code>x|y</code></td><td style=\"text-align:right\"></td></tr><tr><td style=\"text-align:left\">2</td><td style=\"text-align:center\">3</td><td style=\"text-align:right\">4</td></tr></tbody></table><p>d</p>");
    same("a | b\n--|--|--", "<p>a | b --|--|--</p>");
    let document = read("One[^b] two[^a] none[^c].\n\n[^a]: First.\n\n    Its second.\n[^b]: Other.");
    assert_eq!(document.paragraphs.len(), 4);
    assert!(document.paragraphs[0].text().ends_with("none[^c]."));
    let page = Html::new(&document, false).body();
    assert!(page.contains("One<sup><a href=\"#note-1\">1</a></sup> two<sup><a href=\"#note-2\">2</a></sup>"), "{page}");
    assert!(page.contains("<li id=\"note-1\"><p>Other.</p>\n</li>\n<li id=\"note-2\"><p>First.</p>\n<p>Its second.</p>"), "{page}");
}

const OWN: &str = "---\nwrite: 1\nauthor: A\n---\n\n{.title}\nReport\n\n{align=center page-break}\nIn the [middle]{.underline color=#c00000}, H[2]{.sub}O and [x]{background=#ffff00}[y]{.super}.\n\n![A lake](lake.jpg){width=50%}\n\n::: table\n::: row head\n::: cell align=center across=2\nBoth\n::: row\n::: cell down=2\n- one\n- two\n::: cell\nright\n::: row\n::: cell\nbelow\n:::\n\nEnd.\n";

#[test]
fn a_file_of_our_own_says_more() {
    let document = read(OWN);
    assert!(document.own);
    let p = &document.paragraphs;
    assert_eq!((p[0].kind, p[0].text()), (Kind::Matter, "---\nauthor: A\n---"));
    assert_eq!((p[1].kind, p[1].text()), (Kind::Title, "Report"));
    assert_eq!((p[2].align, p[2].page, p[2].text()), (Align::Centre, true, "In the middle, H2O and xy."));
    let look = |word: &str| p[2].rich.look(p[2].text().find(word).unwrap());
    assert_eq!((look("middle").marks, look("middle").colour, look("2O").marks, look("xy").behind, look("y.").marks), (UNDERLINE, Some([0xC0, 0, 0]), LOWERED, Some([255, 255, 0]), RAISED));
    assert!(matches!(document.get(p[3].rich.look(0).object), Some(Thing::Image { width: 50, words, .. }) if words == "A lake"));
    let cells: Vec<(u32, u16, u16, u16, bool, &str)> = p.iter().filter_map(|p| match p.within.first() { Some(Frame::Cell(cell)) => Some((cell.row, cell.column, cell.down, cell.across, cell.head, p.text())), _ => None }).collect();
    assert_eq!(cells, [(0, 0, 1, 2, true, "Both"), (1, 0, 2, 1, false, "one"), (1, 0, 2, 1, false, "two"), (1, 1, 1, 1, false, "right"), (2, 1, 1, 1, false, "below")]);
    assert!(Html::new(&document, false).body().contains("<th style=\"text-align:center\" colspan=\"2\">Both"));
    // Written as it was, and the same again when nothing of the file is at hand.
    assert_eq!(writing::write(&document).text, OWN);
    let mut other = document.clone();
    for paragraph in &mut other.paragraphs { paragraph.origin = None; }
    other.source = Source::default();
    let written = writing::write(&other);
    assert_eq!(written.lost, None);
    assert_eq!(written.text, OWN);
    // Without the first lines the same signs are text.
    let plain = read(OWN.split_once("---\n\n").unwrap().1);
    assert!(!plain.own && plain.paragraphs[0].text() == "{.title}\nReport" && plain.paragraphs[1].text().contains("[middle]{.underline color=#c00000}"));
}

#[test]
fn another_version_is_refused_by_its_number() {
    assert_eq!(blocks::read("---\nwrite: 2\n---\n\na\n").err().as_deref(), Some("WRITTEN IN FORMAT 2; THIS PROGRAM READS FORMAT 1"));
    // Not a head at all, or one that says nothing of us.
    for text in ["---\n\nwrite: 2\n---\n", "a\n\n---\nwrite: 2\n---\n", "---\ntitle: write\n---\na\n"] { assert!(!read(text).own, "{text:?}"); }
}

#[test]
fn a_document_that_needs_it_becomes_one_of_our_own() {
    let mut document = read("One\n\n[a]: /u\n\nTwo [a]\n");
    document.paragraphs[1].rich.dress(0..3, |look| look.marks |= UNDERLINE);
    document.paragraphs[1].origin = None;
    let written = writing::write(&document);
    assert_eq!((written.text.as_str(), written.lost), ("---\nwrite: 1\n---\n\nOne\n\n[a]: /u\n\n[Two]{.underline} [a](/u)\n", None));
    // What stood as text and would now mean something is written anew.
    let mut document = read("{.title}\nTop\n\n* a\n\nOne\n");
    document.paragraphs[2].align = Align::Right;
    document.paragraphs[2].origin = None;
    let written = writing::write(&document);
    assert_eq!((written.text.as_str(), written.lost), ("---\nwrite: 1\n---\n\n\\{.title}\nTop\n\n- a\n\n{align=right}\nOne\n", None));
}

#[test]
fn what_was_not_changed_stays_byte_for_byte() {
    let file = "Title\r\n=====\r\n\r\n\r\n* one\r\n* two  \r\n   __strong__\r\n\r\n[ref]:   <http://a.b>   'T'\r\nLast *line*, see [ref]\r\n   \r\n| a|b |\r\n|--|:--|\r\n|1 | 2|\r\n+ x\r\n";
    let document = read(file);
    assert_eq!(writing::write(&document).text, file);
    let at = |text: &str| document.paragraphs.iter().position(|p| p.text().starts_with(text)).unwrap();
    let changed = |nth: usize, by: &str| { let mut document = document.clone(); document.paragraphs[nth].rich = Rich::plain(by); document.paragraphs[nth].origin = None; let written = writing::write(&document); assert_eq!(written.lost, None, "{}", written.text); written.text };
    assert_eq!(changed(at("Title"), "New # name"), file.replace("Title\r\n=====", "# New # name").replace("\r\n\r\n\r\n*", "\r\n\r\n*"));
    assert_eq!(changed(at("Last"), "Other"), file.replace("Last *line*, see [ref]\r\n   \r\n", "\r\nOther\r\n\r\n"));
    // A changed item is written with its list, whose sign is kept from its neighbours'.
    assert_eq!(changed(at("one"), "1. first"), file.replace("* one\r\n* two  \r\n   __strong__", "- 1\\. first\r\n- two\\\r\n  **strong**").replace("'T'\r\n", "'T'\r\n\r\n"));
    // Taken away, added and moved.
    let mut other = document.clone();
    other.paragraphs.remove(0);
    let last = other.paragraphs.pop().unwrap();
    other.paragraphs.insert(0, last);
    other.paragraphs.push(Paragraph::body("new"));
    let written = writing::write(&other);
    assert_eq!(written.lost, None);
    assert_eq!(written.text, "+ x\r\n\r\n* one\r\n* two  \r\n   __strong__\r\n\r\n[ref]:   <http://a.b>   'T'\r\nLast *line*, see [ref]\r\n   \r\n| a|b |\r\n|--|:--|\r\n|1 | 2|\r\n\r\nnew\r\n");
}

#[test]
fn a_page_brings_no_programs() {
    let document = read("# A <script>alert(1)</script> & co\n\n<script>bad()</script>\n\n[go](javascript:bad()) [well](JaVa\u{200B}Script:x) ![p](\"onerror=x) `<i>`\n");
    let page = hypertext::page(&document, "file.md");
    assert!(page.contains("<title>A alert(1) &amp; co</title>"), "{page}");
    assert!(!page.contains("<script") && !page.contains("javascript:") && page.contains("<a href=\"\">go</a>") && page.contains("src=\"%22onerror=x\"") && page.contains("&lt;i&gt;"), "{page}");
}

/// Numbers that come out the same each time.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as usize % sides }
    fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T { &of[self.roll(of.len())] }
}

const SCRAPS: [&str; 64] = [
    "слово", "word", "a", "b1", " ", " ", " ", "  ", "*", "**", "***", "_", "__", "~", "~~", "`", "``", "[", "]", "(", ")", "<", ">", "&", "&amp;", "!", "\\", "\\\\", "#", "# ", "## ", "+", "+ ", "- ", "-", "---", "=", "===", "|", "| - |",
    ":", ":::", "{", "}", "{.underline}", ".", "1. ", "2) ", "10", "\"", "'", ",", "e\u{301}", "№", "—", "\t", "http://a.b/c", "<b>", "</b>", "<!--", "-->", "[ ] ", "^", "«",
];

fn words(dice: &mut Dice, most: usize) -> String { (0..dice.roll(most + 1)).map(|_| *dice.one(&SCRAPS)).collect() }

fn dressed(dice: &mut Dice, document: &mut Document, own: bool, notes: &[Id]) -> Rich {
    let mut rich = Rich::default();
    for _ in 0..dice.roll(6) {
        let mut look = Look::default();
        for mark in [STRONG, EMPHASIS, STRUCK, CODE] { if dice.roll(4) == 0 { look.marks |= mark; } }
        if own { for mark in [UNDERLINE, RAISED, LOWERED] { if dice.roll(7) == 0 { look.marks |= mark; } } if dice.roll(7) == 0 { look.colour = Some([200, 0, 16]); } if dice.roll(9) == 0 { look.behind = Some([255, 255, 0]); } }
        if dice.roll(6) == 0 { look.link = document.thing(Thing::Link { to: ["http://a.b/c", "", "a b", "x(y)", "#sec|t", "\\<&amp;"][dice.roll(6)].into(), title: words(dice, 1) }); }
        match dice.roll(12) {
            0 => { look.object = document.thing(Thing::Image { from: "p.png".into(), words: words(dice, 3).replace(['\t'], " "), title: words(dice, 1), width: if own { dice.roll(2) as u8 * 50 } else { 0 } }); look.marks &= !CODE; }
            1 if !notes.is_empty() => { look.object = *dice.one(notes); look.marks &= !CODE; look.link = 0; }
            2 => { look.object = document.thing(Thing::Tag(["<b>", "</b>", "<i class='x'>"][dice.roll(3)].into())); look.marks &= !CODE; }
            3 => { rich.push(["\n", "\u{2028}"][dice.roll(2)], look); continue; }
            _ => {}
        }
        if look.object != 0 { rich.push("\u{FFFC}", look); } else { rich.push(&words(dice, 4), look); }
    }
    rich
}

fn grown(dice: &mut Dice, document: &mut Document, within: &[Frame], own: bool, notes: &[Id], depth: usize) {
    for _ in 0..1 + dice.roll(3) {
        let mut paragraph = Paragraph { within: within.to_vec(), ..Paragraph::default() };
        let inside = |frame: Frame| { let mut within = within.to_vec(); within.push(frame); within };
        match dice.roll(if depth < 3 { 14 } else { 9 }) {
            0..=4 => { paragraph.rich = dressed(dice, document, own, notes); if own { match dice.roll(8) { 0 => paragraph.kind = Kind::Title, 1 => paragraph.align = Align::Centre, 2 => paragraph.page = true, _ => {} } } }
            5 | 6 => { paragraph.kind = Kind::Heading(1 + dice.roll(6) as u8); paragraph.rich = dressed(dice, document, own, notes); if own && dice.roll(6) == 0 { paragraph.align = Align::Right; } }
            7 => paragraph.kind = Kind::Rule,
            8 => { paragraph.kind = Kind::Code; paragraph.rich = Rich::plain(&(0..dice.roll(4)).map(|_| words(dice, 4)).collect::<Vec<_>>().join("\n")); paragraph.info = ["", "rust", "a`b", "x &amp; y"][dice.roll(4)].into(); }
            9 => { let id = document.number(); grown(dice, document, &inside(Frame::Quote(id)), own, notes, depth + 1); continue; }
            10..=12 => {
                let (list, from, loose) = (document.number(), [None, Some(1), Some(0), Some(7)][dice.roll(4)], dice.roll(2) == 0);
                for _ in 0..1 + dice.roll(3) { let item = document.number(); let ticked = [None, None, Some(true), Some(false)][dice.roll(4)]; grown(dice, document, &inside(Frame::Item(Item { list, item, from, loose, ticked })), own, notes, depth + 1); }
                continue;
            }
            _ => {
                let (table, columns, rows) = (document.number(), 1 + dice.roll(3), 1 + dice.roll(3));
                let align: Vec<Align> = (0..columns).map(|_| [Align::Own, Align::Left, Align::Centre, Align::Right][dice.roll(4)]).collect();
                let blocks = own && dice.roll(2) == 0;
                for row in 0..rows { for column in 0..columns {
                    let within = inside(Frame::Cell(Cell { table, row: row as u32, column: column as u16, down: 1, across: 1, head: row == 0, align: align[column] }));
                    if blocks { grown(dice, document, &within, own, notes, depth + 1); } else { let rich = dressed(dice, document, own, notes); document.paragraphs.push(Paragraph { within, rich, ..Paragraph::default() }); }
                } }
                continue;
            }
        }
        document.paragraphs.push(paragraph);
    }
}

fn rounds(few: u64) -> u64 { std::env::var("MIND_ROUNDS").ok().and_then(|rounds| rounds.parse().ok()).unwrap_or(few) }

#[test]
fn any_document_is_written_and_read_again() {
    let mut bad = 0;
    for seed in 1..=rounds(1200) {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let own = seed % 2 == 0;
        let mut document = Document { own, ..Document::default() };
        let notes: Vec<Id> = (0..dice.roll(3)).map(|nth| document.thing(Thing::Note(format!("n{nth}")))).collect();
        grown(&mut dice, &mut document, &[], own, &notes, 0);
        for &note in &notes { grown(&mut dice, &mut document, &[Frame::Note(note)], own, &notes, 1); }
        let written = writing::write(&document);
        if let Some(nth) = written.lost {
            bad += 1;
            // The fewest paragraphs that still lose something say more.
            let mut nth = 0;
            while nth < document.paragraphs.len() { let taken = document.paragraphs.remove(nth); if writing::write(&document).lost.is_none() { document.paragraphs.insert(nth, taken); nth += 1; } }
            let written = writing::write(&document);
            let nth = written.lost.unwrap_or(0);
            let wanted = settled::settled(&document);
            if wanted.paragraphs.len() <= std::env::var("MIND_SHORT").ok().and_then(|n| n.parse().ok()).unwrap_or(0) { println!("SEED {seed} paragraph {nth}\n{}\nWANT {:?}\nGOT  {:?}\n", written.text, wanted.paragraphs.get(nth), settled::settled(&read(&written.text)).paragraphs.get(nth)); }
            continue;
        }
        // What was read is written the same way again.
        assert_eq!(writing::write(&read(&written.text)).text, written.text, "seed {seed}");
    }
    assert_eq!(bad, 0, "documents that lost something");
}

#[test]
fn any_text_is_read_and_left_as_it_was() {
    let mut bad = 0;
    for seed in 1..=rounds(2000) {
        let mut dice = Dice(seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
        let mut text = if seed % 3 == 0 { String::from("---\nwrite: 1\n---\n") } else { String::new() };
        for _ in 0..dice.roll(12) {
            text.push_str(["", "", "> ", "- ", "  ", "    ", "1. ", "[^n]: ", "[a]: "][dice.roll(9)]);
            text.push_str(&words(&mut dice, 5));
            text.push_str(["\n", "\n", "\n\n", "  \n", "\r\n"][dice.roll(5)]);
        }
        let mut document = read(&text);
        for block in &document.source.blocks { assert!(block.whole.start <= block.bytes.start && block.bytes.end <= block.whole.end, "seed {seed}\n{text:?}\n{:?}", document.source.blocks); }
        let kept = writing::write(&document);
        if !document.source.blocks.is_empty() { assert!(kept.text == text || kept.text.trim_end_matches(['\n', '\r']) == text.trim_end_matches(['\n', '\r']), "seed {seed}\n{text:?}\n{:?}", kept.text); }
        // Some of it changed and some moved: the rest stays, and nothing is lost.
        let mut other = document.clone();
        for paragraph in &mut other.paragraphs { if dice.roll(3) == 0 { paragraph.origin = None; } }
        if other.paragraphs.iter().all(|p| p.within.is_empty()) && other.paragraphs[0].kind != Kind::Matter { let by = dice.roll(other.paragraphs.len()); other.paragraphs.rotate_left(by); }
        let written = writing::write(&other);
        assert!(written.lost.is_none(), "seed {seed}\n{text:?}\n{:?}", written.text);
        for paragraph in &mut document.paragraphs { paragraph.origin = None; }
        document.source = Source::default();
        let written = writing::write(&document);
        if let Some(nth) = written.lost {
            bad += 1;
            if bad <= 3 { println!("SEED {seed} paragraph {nth}\n{text:?}\n{:?}\nWANT {:?}\nGOT  {:?}\n", written.text, settled::settled(&document).paragraphs.get(nth), settled::settled(&read(&written.text)).paragraphs.get(nth)); }
        }
    }
    assert_eq!(bad, 0, "texts that lost something");
}

/// A text of our format with `¦` where the cursor is and `‹` where the selection began.
fn editor(text: &str) -> Editor {
    let mut document = read(&format!("---\nwrite: 1\n---\n{text}"));
    let mut places = [None; 2];
    for (which, sign) in ["¦", "‹"].into_iter().enumerate() {
        for (nth, paragraph) in document.paragraphs.iter_mut().enumerate() {
            let Some(at) = paragraph.text().find(sign) else { continue };
            paragraph.rich.replace(at..at + sign.len(), &Rich::default());
            places[which] = Some(Place { paragraph: nth, at });
        }
    }
    // The one that stood before the other in its paragraph was found without it.
    if let [Some(cursor), Some(anchor)] = &mut places { if cursor.paragraph == anchor.paragraph && cursor.at > anchor.at { cursor.at -= "‹".len(); } }
    let mut editor = Editor::new(document);
    if let Some(anchor) = places[1] { editor.go(anchor, false); }
    if let Some(cursor) = places[0] { editor.go(cursor, places[1].is_some()); }
    editor
}
/// The document the same way.
fn seen(editor: &Editor) -> String {
    let mut document = editor.document.clone();
    let selected = editor.selected;
    let mut signs = vec![(selected.cursor, "¦")];
    if let Some(anchor) = selected.anchor.filter(|&anchor| anchor != selected.cursor) { signs.push((anchor, "‹")); }
    signs.sort();
    for (place, sign) in signs.into_iter().rev() {
        let rich = &mut document.paragraphs[place.paragraph].rich;
        let (look, next) = (if place.at > 0 { rich.look(editing::before(&rich.text, place.at)) } else { Look::default() }, rich.look(place.at));
        let look = if look == next { look } else { Look::default() };
        let mut mark = Rich::default();
        mark.push(sign, Look { object: 0, ..look });
        rich.replace(place.at..place.at, &mark);
    }
    writing::piece(&document).trim_start_matches("---\nwrite: 1\n---\n\n").trim_end().to_string()
}
#[track_caller]
fn turns(before: &str, what: impl FnOnce(&mut Editor) -> Done, after: &str) {
    let mut one = editor(before);
    let was = one.document.paragraphs.clone();
    let done = what(&mut one);
    assert_eq!(seen(&one), after, "{before:?} {done:?}");
    sound(&one).unwrap();
    while one.undo(false) {}
    assert_eq!(one.document.paragraphs, was);
}
fn types(editor: &mut Editor, text: &str) -> Done { for c in text.chars() { if c == '\n' { editor.enter()?; } else { editor.typed(c)?; } } Ok(()) }

#[test]
fn a_text_is_typed_and_taken_away() {
    turns("¦", |e| types(e, "Some words\nand more"), "Some words\n\nand more¦");
    turns("One **two¦** three", |e| types(e, "x"), "One **twox**¦ three");
    turns("One **two** ¦three", |e| types(e, "x "), "One **two** x ¦three");
    turns("a [b¦c](/u) d", |e| types(e, "x"), "a [bx¦c](/u) d");
    turns("a [bc](/u)¦ d", |e| types(e, "x"), "a [bc](/u)x¦ d");
    turns("One ‹two¦ three", |e| types(e, "x"), "One x¦ three");
    turns("One tw‹o\n\n- a\n- b¦c", |e| types(e, "x"), "One twx¦c");
    turns("e\u{301}¦a", |e| e.erase(true, false), "¦a");
    turns("one two¦ three", |e| e.erase(true, true), "one ¦ three");
    turns("one ¦two three", |e| e.erase(false, true), "one ¦three");
    turns("# Head¦", |e| types(e, "\nx"), "# Head\n\nx¦");
    turns("# He¦ad", |e| e.enter(), "# He\n\n# ¦ad");
    turns("a\n\n# ¦Head", |e| types(e, "\n"), "a\n\n&nbsp;\n\n# ¦Head");
    turns("One ¦two", |e| e.line_end(), "One \\\n¦two");
    turns("```\na¦\nb\n```", |e| types(e, "\nx"), "```\na\nx¦\nb\n```");
    turns("```rust\na¦\n```", |e| types(e, "\n\nx"), "```rust\na\n```\n\nx¦");
    turns("¦", |e| types(e, "```rust\nlet a;\n\n---\nb"), "```rust\nlet a;\n```\n\n---\n\nb¦");
}

#[test]
fn signs_become_looks_as_they_are_typed() {
    turns("¦", |e| types(e, "# One\n- a\nb\n\nc"), "# One\n\n- a\n- b\n\nc¦");
    turns("¦", |e| types(e, "3. a\nb"), "3. a\n4. b¦");
    turns("¦", |e| types(e, "[x] a\nb"), "- [x] a\n- [ ] b¦");
    turns("¦", |e| types(e, "- [ ] a\nb"), "- [ ] a\n- [ ] b¦");
    turns("¦", |e| types(e, "> a\nb\n\nc"), "> a\n>\n> b\n\nc¦");
    turns("¦", |e| types(e, "###### a"), "###### a¦");
    turns("¦", |e| types(e, "####### a 1.5 - b"), "####### a 1.5 - b¦");
    // The sign itself is wanted: a step back.
    let mut one = editor("¦");
    types(&mut one, "- ").unwrap();
    assert!(one.undo(false));
    types(&mut one, "a").unwrap();
    assert_eq!(seen(&one), "\\- a¦");
}

#[test]
fn lists_are_made_and_left() {
    turns("- one\n- t¦wo\n\n  more\n- three", |e| e.enter(), "- one\n\n- t\n\n- ¦wo\n\n  more\n\n- three");
    turns("- one\n\n  mo¦re\n- three", |e| e.enter(), "- one\n\n  mo\n\n  ¦re\n\n- three");
    turns("- one¦\n- three", |e| e.another(), "- one\n\n  ¦\n\n- three");
    turns("- one\n- ¦two\n- three", |e| e.enter(), "- one\n-\n- ¦two\n- three");
    turns("1. one\n2. ¦\n3. three", |e| e.enter(), "1. one\n\n¦\n\n2. three");
    turns("1. one\n2. ¦two\n3. three", |e| e.erase(true, false), "1. one\n\n¦two\n\n2. three");
    turns("- one\n\n¦two\n\n- three", |e| e.erase(true, false), "- one¦two\n- three");
    turns("- one\n- two¦\n  - in\n- three", |e| e.erase(false, false), "- one\n- two¦in\n- three");
    turns("‹one\n\ntwo\n\nthree¦", |e| e.list(List::Bullets), "- ‹one\n- two\n- three¦");
    turns("- a\n\n¦one\n\n- b", |e| e.list(List::Bullets), "- a\n- ¦one\n- b");
    turns("- a\n- ¦one\n- b", |e| e.list(List::Numbers), "1. a\n2. ¦one\n3. b");
    turns("- a\n- ¦one\n- b", |e| e.list(List::Boxes), "- [ ] a\n- [ ] ¦one\n- [ ] b");
    turns("- a\n- ¦one\n- b", |e| e.list(List::Bullets), "- a\n\n¦one\n\n- b");
    turns("- a\n- ¦b\n- c", |e| e.indent(false), "- a\n  - ¦b\n- c");
    turns("- a\n  - x\n- ‹b\n  - y\n- c¦", |e| e.indent(false), "- a\n  - x\n  - ‹b\n    - y\n  - c¦");
    turns("- a\n  - ¦b\n  - c\n- d", |e| e.indent(true), "- a\n- ¦b\n  - c\n- d");
    turns("- a\n  1. b\n  2. ¦\n- d", |e| e.enter(), "- a\n  1. b\n- ¦\n- d");
    turns("- ¦a", |e| e.indent(false), "- ¦a");
    turns("- [ ] a\n- [ ] ¦b", |e| e.tick(), "- [ ] a\n- [x] ¦b");
}

#[test]
fn paragraphs_take_kinds_quotes_and_places() {
    turns("One ¦two", |e| e.kind(Kind::Heading(2)), "## One ¦two");
    turns("## One ¦two", |e| e.kind(Kind::Heading(2)), "One ¦two");
    turns("‹One\n\n# two\n\n¦three", |e| e.kind(Kind::Title), "{.title}\n‹One\n\n{.title}\ntwo\n\n¦three");
    turns("‹One\n\ntwo¦", |e| e.code(), "```\nOne\ntwo¦\n```");
    turns("```\nOne\ntwo¦\n```", |e| e.code(), "‹One\n\ntwo¦");
    turns("One ¦two", |e| e.align(Align::Centre), "{align=center}\nOne ¦two");
    turns("a\n\nOne ¦two", |e| e.page(), "a\n\n{page-break}\nOne ¦two");
    turns("a\n\n{page-break}\n¦two", |e| e.erase(true, false), "a\n\n¦two");
    turns("a\n\nOne ¦two", |e| e.rule(), "a\n\nOne&#32;\n\n---\n\n¦two");
    turns("a\n\n---\n¦two", |e| e.erase(true, false), "a\n\n¦two");
    turns("‹a\n\nb¦\n\nc", |e| e.quote(), "> ‹a\n>\n> b¦\n\nc");
    turns("> a\n>\n> ¦b\n>\n> c", |e| e.quote(), "> a\n\n¦b\n\n> c");
    turns("- ‹a\n- b¦\n- c", |e| e.quote(), "> - ‹a\n> - b¦\n\n- c");
    turns("> a\n>\n> ¦", |e| e.enter(), "> a\n\n¦");
}

#[test]
fn looks_are_put_on_and_off() {
    turns("One ‹two¦ three", |e| e.mark(STRONG), "One ‹**two**¦ three");
    turns("One **‹two¦** three", |e| e.mark(STRONG), "One ‹two¦ three");
    turns("‹One\n\n*tw¦o*", |e| e.mark(EMPHASIS), "‹*One*\n\n*tw¦o*");
    turns("One¦", |e| { e.mark(STRONG)?; types(e, "x")?; e.mark(STRONG)?; types(e, "y") }, "One**x**y¦");
    turns("H‹2¦O", |e| { e.mark(RAISED)?; e.mark(LOWERED) }, "H‹[2]{.sub}¦O");
    turns("One ‹two¦", |e| e.set_link("/u", "t"), "One ‹[two](/u \"t\")¦");
    turns("One [t¦wo](/u) x", |e| e.set_link("/v", ""), "One [t¦wo](/v) x");
    turns("One [t¦wo](/u) x", |e| e.set_link("", ""), "One t¦wo x");
    turns("One ¦x", |e| e.set_link("http://a.b", ""), "One <http://a.b>¦x");
    turns("One ¦x", |e| e.set_image(Thing::Image { from: "a.png".into(), words: "A".into(), title: String::new(), width: 50 }), "One ![A](a.png){width=50%}¦x");
    turns("One¦ x\n\ny", |e| { e.note()?; types(e, "Said.") }, "One[^1] x\n\ny\n\n[^1]: Said.¦");
    turns("One[^1] x\n\ny[^1]¦\n\n‹z\n\n[^1]: Said.", |e| { let end = e.end(); e.go(end, true); e.erase(true, false) }, "One x\n\ny\n\n¦");
    turns("One[^1]¦ x\n\n[^1]: Said.", |e| { assert!(e.follow_note()); types(e, "a")?; assert!(e.follow_note()); types(e, "b") }, "One[^1]b¦ x\n\n[^1]: aSaid.");
}

const GRID: &str = "| a | b |\n| --- | ---: |\n| c | ¦d |\n| e | f |";

#[test]
fn tables_are_made_and_changed() {
    turns("x¦", |e| { e.insert_table(2, 2, true)?; types(e, "1")?; e.next_cell(false); types(e, "2") }, "x\n\n| 1 | 2¦ |\n| --- | --- |\n|  |  |");
    turns("| a |\n| --- |\n| b¦ |", |e| { e.next_cell(false); types(e, "c")?; e.next_cell(true); types(e, "d") }, "| a |\n| --- |\n| d¦b |\n| c |");
    turns(GRID, |e| e.change_table(Cells::Above), "| a | b |\n| --- | ---: |\n|  | ¦ |\n| c | d |\n| e | f |");
    turns(GRID, |e| e.change_table(Cells::Below), "| a | b |\n| --- | ---: |\n| c | d |\n|  | ¦ |\n| e | f |");
    turns(GRID, |e| e.change_table(Cells::Before), "| a |  | b |\n| --- | --- | ---: |\n| c | ¦ | d |\n| e |  | f |");
    turns(GRID, |e| e.change_table(Cells::RowsOut), "| a | b |\n| --- | ---: |\n| e | ¦f |");
    turns(GRID, |e| e.change_table(Cells::ColumnsOut), "| a |\n| --- |\n| ¦c |\n| e |");
    turns(&format!("x\n\n{GRID}\n\ny"), |e| e.change_table(Cells::Out), "x\n\n¦y");
    turns(GRID, |e| e.align_columns(Align::Centre), &GRID.replace("---:", ":---:"));
    turns("| a | b |\n| --- | --- |\n| ‹c | d |\n| e | f¦ |", |e| { e.change_table(Cells::Join)?; e.change_table(Cells::Above) }, "::: table\n::: row head\n::: cell\na\n::: cell\nb\n::: row\n::: cell\n¦\n::: cell\n::: row\n::: cell down=2 across=2\nc\n\nd\n\ne\n\nf\n::: row\n:::");
    turns("| a | b |\n| --- | --- |\n| ‹c | d¦ |", |e| { e.change_table(Cells::Join)?; e.change_table(Cells::Part) }, "::: table\n::: row head\n::: cell\na\n::: cell\nb\n::: row\n::: cell\n¦c\n\nd\n::: cell\n:::");
    // What goes across cells leaves them, and a table that is within goes.
    turns("| a | b |\n| --- | --- |\n| c‹1 | d |\n| e | 2¦f |", |e| e.erase(true, false), "| a | b |\n| --- | --- |\n| c¦ |  |\n|  | f |");
    turns("x‹1\n\n| a | b |\n| --- | --- |\n| c | d |\n\n2¦y", |e| e.erase(true, false), "x¦y");
    turns("x‹1\n\n| a | b |\n| --- | --- |\n| c | 2¦d |", |e| e.erase(true, false), "x¦\n\n|  |  |\n| --- | --- |\n|  | d |");
}

#[test]
fn a_copy_is_put_in_elsewhere() {
    let copied = |from: &str, into: &str, after: &str| { let clip = editor(from).taken().unwrap(); turns(into, |e| e.paste(&clip), after); };
    copied("One **t‹wo** [th¦ree](/u)", "a¦b", "a**wo** [th](/u)¦b");
    copied("On‹e\n\ntwo\n\nth¦ree", "a¦b", "ae\n\ntwo\n\nth¦b");
    copied("- ‹a\n- b¦", "x\n\n¦", "x\n\n- a\n- b¦");
    copied("- ‹a\n- b¦", "1. x\n2. ¦\n3. y", "1. x\n2. a\n3. b¦\n4. y");
    copied("- o\n  - ‹a\n  - b¦", "x¦y", "x\n\n- a\n- b\n\n¦y");
    copied("| ‹a |\n| --- |\n| b |\n\nc¦", "| x |\n| --- |\n| ¦ |", "::: table\n::: row head\n::: cell\nx\n::: row\n::: cell\n| a |\n| --- |\n| b |\n\nc¦\n:::");
    copied("| a | b | c |\n| --- | --- | --- |\n| d | ‹e | f |\n| g | h¦ | i |", "¦", "::: table\n::: row\n::: cell\n::: cell\ne\n::: cell\nf\n::: row\n::: cell\ng\n::: cell\nh\n::: cell\n¦\n:::");
    copied("One ‹![p](q.png)¦", "a¦", "a![p](q.png)¦");
    copied("# ‹One¦", "a¦b", "aOne¦b");
    let clip = editor("‹# One\n\n1. a\n2. b\n\n| c | d |\n| --- | --- |\n| e ![pic](q) | f |¦").taken();
    assert!(clip.is_none());
    let mut one = editor("# One\n\n1. a\n2. b\n\n   more\n\n| c | d |\n| --- | --- |\n| e ![pic](q) | f |");
    one.select_all();
    assert_eq!(clip::plain(&one.taken().unwrap()), "One\n1. a\n2. b\n  more\nc\td\ne pic\tf");
    turns("a¦", |e| e.paste(&clip::from_text("x\r\n\r\ny")), "ax\n\ny¦");
    turns("```\na¦\n```", |e| e.paste(&clip::from_text("x\ny")), "```\nax\ny¦\n```");
}

/// Whether a document is what the editor takes it for.
fn sound(editor: &Editor) -> Result<(), String> {
    let document = &editor.document;
    let cursor = editor.cursor();
    if !document.paragraphs.get(cursor.paragraph).is_some_and(|p| p.text().is_char_boundary(cursor.at)) { return Err(format!("cursor {cursor:?}")); }
    let mut seen = std::collections::HashSet::new();
    let mut lists = std::collections::HashMap::new();
    let mut grids: std::collections::HashMap<Id, Vec<Cell>> = std::collections::HashMap::new();
    for (nth, paragraph) in document.paragraphs.iter().enumerate() {
        let err = |what: &str| Err(format!("{what} at {nth}: {paragraph:?}"));
        let rich = &paragraph.rich;
        if rich.runs.iter().map(|run| run.len).sum::<usize>() != rich.text.len() || rich.runs.iter().any(|run| run.len == 0) || rich.runs.windows(2).any(|pair| pair[0].look == pair[1].look) { return err("runs"); }
        if rich.spans().any(|(range, look)| (look.object != 0) != rich.text[range.clone()].contains(OBJECT) || (look.object != 0 && document.get(look.object).is_none())) { return err("objects"); }
        if paragraph.raw() && rich.runs.iter().any(|run| run.look != Look::default()) { return err("a look in code"); }
        if paragraph.kind == Kind::Matter && nth > 0 { return err("matter"); }
        let before = nth.checked_sub(1).map(|at| &document.paragraphs[at].within[..]).unwrap_or(&[]);
        let common = shared(before, &paragraph.within);
        for (depth, frame) in paragraph.within.iter().enumerate() {
            let number = match frame { Frame::Quote(id) => (0, *id, 0, 0), Frame::Item(item) => (1, item.item, 0, 0), Frame::Cell(cell) => (2, cell.table, cell.row, cell.column), Frame::Note(id) => (3, *id, 0, 0) };
            if depth < common { if before[depth] != *frame { return err("two views of a container"); } } else if !seen.insert(number) { return err("a container met again"); }
            if let Frame::Item(item) = frame {
                let of = (item.from, item.loose, depth);
                if *lists.entry(item.list).or_insert(of) != of { return err("a list's items differ"); }
                if depth >= common && nth > 0 && lists.contains_key(&item.list) && seen.contains(&(4, item.list, 0, 0)) && !(common == depth && before.get(depth).is_some_and(|other| other.akin(frame))) { return err("a list met again"); }
                seen.insert((4, item.list, 0, 0));
            }
            if let (Frame::Cell(cell), true) = (frame, depth >= common) { grids.entry(cell.table).or_default().push(*cell); }
            if matches!(frame, Frame::Note(_)) && depth > 0 { return err("a note within"); }
        }
    }
    for cells in grids.values() {
        if cells.windows(2).any(|pair| (pair[0].row, pair[0].column) >= (pair[1].row, pair[1].column)) { return Err(format!("cells out of order {cells:?}")); }
        let (rows, columns) = cells.iter().fold((0, 0), |(rows, columns), cell| (rows.max(cell.row + u32::from(cell.down)), columns.max(cell.column + cell.across)));
        let mut taken = std::collections::HashSet::new();
        for cell in cells { for row in cell.row..cell.row + u32::from(cell.down) { for column in cell.column..cell.column + cell.across { if !taken.insert((row, column)) { return Err(format!("cells over one another {cells:?}")); } } } }
        if taken.len() != rows as usize * usize::from(columns) { return Err(format!("a hole in a table {cells:?}")); }
    }
    Ok(())
}

fn acts(dice: &mut Dice, e: &mut Editor, clip: &mut Option<Document>) -> &'static str {
    if dice.roll(3) == 0 { let paragraph = dice.roll(e.document.paragraphs.len()); let at = dice.roll(e.document.paragraphs[paragraph].text().len() + 1); let select = dice.roll(2) == 0; e.go(Place { paragraph, at }, select); }
    let _ = match dice.roll(40) {
        0..=4 => { let _ = types(e, dice.one(&["word", " ", "- ", "# ", "1. ", "> ", "[ ] ", "[x] ", "a\nb", "---\n", "```\n", "\n"])); return "type"; }
        5 | 6 => { let _ = e.enter(); return "enter"; }
        7 => { let _ = e.another(); return "another"; }
        8 => { let _ = e.line_end(); return "line end"; }
        9..=12 => { let _ = e.erase(true, dice.roll(3) == 0); return "backspace"; }
        13 | 14 => { let _ = e.erase(false, dice.roll(3) == 0); return "delete"; }
        15 => { let _ = e.mark(*dice.one(&[STRONG, EMPHASIS, CODE, STRUCK, UNDERLINE, RAISED, LOWERED])); return "mark"; }
        16 => { let _ = e.looks(|look| look.colour = Some([1, 2, 3])); return "colour"; }
        17 => { let _ = e.kind(*dice.one(&[Kind::Body, Kind::Title, Kind::Heading(2)])); return "kind"; }
        18 => { let _ = e.code(); return "code"; }
        19 => { let _ = e.align(*dice.one(&[Align::Own, Align::Centre])); return "align"; }
        20 => { let _ = e.page(); return "page"; }
        21 => { let _ = e.rule(); return "rule"; }
        22..=24 => { let _ = e.list(*dice.one(&[List::Bullets, List::Numbers, List::Boxes])); return "list"; }
        25 | 26 => { let _ = e.indent(false); return "indent"; }
        27 => { let _ = e.indent(true); return "outdent"; }
        28 => { let _ = e.quote(); return "quote"; }
        29 => { let _ = e.tick(); return "tick"; }
        30 => { let _ = e.note(); return "note"; }
        31 => { e.follow_note(); return "follow"; }
        32 => { let _ = e.insert_table(1 + dice.roll(3), 1 + dice.roll(3), dice.roll(2) == 0); return "table"; }
        33 | 34 => { let what = *dice.one(&[Cells::Above, Cells::Below, Cells::Before, Cells::After, Cells::RowsOut, Cells::ColumnsOut, Cells::Out, Cells::Join, Cells::Part, Cells::Head]); let _ = e.change_table(what); return ["above", "below", "before", "after", "rows out", "columns out", "table out", "join", "part", "head"][what as usize]; }
        35 => { let _ = e.align_columns(Align::Right); return "columns"; }
        36 => { e.next_cell(dice.roll(2) == 0); return "next cell"; }
        37 => if let Some(taken) = e.taken() { *clip = Some(taken); return "copy"; },
        38 => if let Some(clip) = clip { let _ = e.paste(clip); return "paste"; },
        _ => { if dice.roll(2) == 0 { let _ = e.set_link("/u", ""); } else { let _ = e.set_image(Thing::Image { from: "p".into(), words: "w".into(), title: String::new(), width: 0 }); } return "link"; }
    };
    "nothing"
}

#[test]
fn any_changes_leave_a_document_whole_and_are_taken_back() {
    for seed in 1..=rounds(1500) {
        let mut dice = Dice(seed.wrapping_mul(0xA24B_AED4_963E_E407) | 1);
        let mut document = Document { own: true, ..Document::default() };
        let notes: Vec<Id> = (0..dice.roll(2)).map(|nth| document.thing(Thing::Note(format!("n{nth}")))).collect();
        if dice.roll(3) > 0 { grown(&mut dice, &mut document, &[], true, &notes, 0); }
        for &note in &notes { grown(&mut dice, &mut document, &[Frame::Note(note)], true, &notes, 1); }
        // As it is read, with where each paragraph stands in the file.
        let text = writing::write(&document).text;
        let mut one = Editor::new(read(&text));
        let was = one.document.paragraphs.clone();
        let mut clip = None;
        let mut before = writing::piece(&one.document);
        for step in 0..12 {
            let place = one.selected;
            let done = acts(&mut dice, &mut one, &mut clip);
            let after = writing::piece(&one.document);
            if let Err(what) = sound(&one) { panic!("seed {seed} step {step} {done} at {place:?}: {what}\n{before}\n=====\n{after}"); }
            before = after;
        }
        let written = writing::write(&one.document);
        if let Some(nth) = written.lost { panic!("seed {seed} paragraph {nth}\nWANT {:?}\nGOT  {:?}\n{}", settled::settled(&one.document).paragraphs.get(nth), settled::settled(&read(&written.text)).paragraphs.get(nth), written.text); }
        let (now, end) = (one.document.paragraphs.clone(), one.selected.cursor);
        comes_back(&mut dice, seed, &one, &text);
        while one.undo(false) {}
        assert_eq!(one.document.paragraphs, was, "seed {seed}: not taken back");
        assert!(!one.modified());
        assert_eq!(writing::write(&one.document).text, text, "seed {seed}");
        let any = one.steps().1 > 0;
        while one.undo(true) {}
        assert_eq!(one.document.paragraphs, now, "seed {seed}: not made again");
        assert!(!any || one.modified() || now == was);
        let _ = end;
    }
}

/// Texts that make a careless reader go over them again and again.
/// A changed document as it is kept for a crash (258-APP-0340): the same out of its bytes, and put over its file, or over what
/// that has become since.
fn comes_back(dice: &mut Dice, seed: u64, one: &Editor, text: &str) {
    let bytes = packed::pack(&one.document, one.selected.cursor);
    let back = || packed::unpack(&bytes).unwrap_or_else(|| panic!("seed {seed}: not read"));
    let (kept, cursor) = back();
    assert_eq!((&kept.paragraphs, &kept.things, kept.own, kept.last, cursor), (&one.document.paragraphs, &one.document.things, one.document.own, one.document.last, one.selected.cursor), "seed {seed}");
    let wanted = writing::write(&one.document).text;
    let mut same = Editor::new(read(text));
    let was = same.document.paragraphs.clone();
    same.restore(kept, cursor);
    assert_eq!((&same.document.paragraphs, writing::write(&same.document).text, same.selected.cursor), (&one.document.paragraphs, wanted, cursor), "seed {seed}");
    assert_eq!(same.modified(), one.document.paragraphs != was);
    same.undo(false);
    assert_eq!((&same.document.paragraphs, writing::write(&same.document).text.as_str()), (&was, text), "seed {seed}");
    let other = format!("{}\n\n[a link](x) and a note[^n0].\n\n[^n0]: Of it.\n\n- {}", if dice.roll(2) == 0 { text } else { "---\nwrite: 1\n---\n" }, words(dice, 4).replace('\n', " "));
    let mut changed = Editor::new(read(&other));
    let was = changed.document.paragraphs.clone();
    let (kept, cursor) = back();
    changed.restore(kept, cursor);
    if let Err(what) = sound(&changed) { panic!("seed {seed}: {what}"); }
    assert_eq!(changed.document.differs(&one.document), None, "seed {seed}");
    let written = writing::write(&changed.document);
    if let Some(nth) = written.lost { panic!("seed {seed} paragraph {nth}\n{}", written.text); }
    changed.undo(false);
    assert_eq!(changed.document.paragraphs, was, "seed {seed}");
    // Broken bytes are no document, or another one.
    for _ in 0..4 {
        let mut bytes = bytes.clone();
        if dice.roll(3) == 0 { bytes.truncate(dice.roll(bytes.len())); assert!(packed::unpack(&bytes).is_none()); continue; }
        for _ in 0..1 + dice.roll(3) { let at = dice.roll(bytes.len()); bytes[at] = dice.roll(256) as u8; }
        let _ = packed::unpack(&bytes);
    }
}

#[test]
fn hostile_texts_are_read_in_a_time_that_grows_with_them() {
    let deep = |sign: &str, n: usize| (0..n).map(|depth| format!("{}{sign}a\n", " ".repeat(depth.min(40) * 2))).collect::<String>();
    let texts: Vec<(&str, Box<dyn Fn(usize) -> String>)> = vec![
        ("quotes", Box::new(|n| ">".repeat(n) + "a")),
        ("quotes in lines", Box::new(|n| "> > > > > > > > a\n".repeat(n / 18))),
        ("items", Box::new(|n| "- ".repeat(n / 2) + "a")),
        ("items in steps", Box::new(move |n| deep("- ", n / 40))),
        ("stars", Box::new(|n| "*".repeat(n))),
        ("stars and letters", Box::new(|n| "*a ".repeat(n / 3))),
        ("stars that open", Box::new(|n| "a**b".repeat(n / 4))),
        ("stars of both kinds", Box::new(|n| "**a*b_c__d ".repeat(n / 11))),
        ("strokes", Box::new(|n| "~~a ".repeat(n / 4))),
        ("open brackets", Box::new(|n| "[".repeat(n))),
        ("open pictures", Box::new(|n| "![".repeat(n / 2))),
        ("closed brackets", Box::new(|n| "[a]".repeat(n / 3))),
        ("nested brackets", Box::new(|n| "[".repeat(n / 2) + &"]".repeat(n / 2))),
        ("nested links", Box::new(|n| "[a](".repeat(n / 4))),
        ("nested pictures", Box::new(|n| "![".repeat(n / 6) + "a" + &"](b)".repeat(n / 6))),
        ("notes", Box::new(|n| "[^a]".repeat(n / 4) + "\n\n[^a]: b")),
        ("named notes", Box::new(|n| (0..n / 12).map(|nth| format!("[^n{nth}]: b\n\n")).collect())),
        ("definitions", Box::new(|n| (0..n / 12).map(|nth| format!("[n{nth}]: /u\n")).collect())),
        ("definitions apart", Box::new(|n| (0..n / 12).map(|nth| format!("[n{nth}]: /u\n\n")).collect())),
        ("backticks", Box::new(|n| (1..).scan(0, |sum, k| { *sum += k + 1; (*sum < n).then_some(k) }).map(|k| "`".repeat(k) + "a").collect())),
        ("comments", Box::new(|n| "a <!-- ".repeat(n / 7))),
        ("tags", Box::new(|n| "<a ".repeat(n / 3))),
        ("tag with names", Box::new(|n| "<a".to_string() + &" a".repeat(n / 2))),
        ("angles", Box::new(|n| "<".repeat(n))),
        ("addresses", Box::new(|n| "<a:".repeat(n / 3))),
        ("entities", Box::new(|n| "&".repeat(n))),
        ("escapes", Box::new(|n| "\\".repeat(n))),
        ("table", Box::new(|n| "|a|b|\n|-|-|\n".to_string() + &"|a|b|\n".repeat(n / 6))),
        ("wide table", Box::new(|n| "|a".repeat(200) + "|\n" + &"|-".repeat(200) + "|\n" + &"|\n".repeat(n / 2))),
        ("table lines without one", Box::new(|n| "a|b\n".repeat(n / 4))),
        ("table of blocks", Box::new(|n| "---\nwrite: 1\n---\n".to_string() + &"::: table\n::: cell\na\n".repeat(n / 22))),
        ("cells of blocks", Box::new(|n| "---\nwrite: 1\n---\n::: table\n".to_string() + &"::: cell down=60000 across=3\n".repeat(n / 29))),
        ("braces", Box::new(|n| "---\nwrite: 1\n---\n".to_string() + &"[a]{.super ".repeat(n / 11))),
        ("words in braces", Box::new(|n| "---\nwrite: 1\n---\n".to_string() + &"[".repeat(n / 8) + "a" + &"]{.sub}".repeat(n / 8))),
        ("colours in turn", Box::new(|n| "---\nwrite: 1\n---\n".to_string() + &"[a]{color=#102030}".repeat(n / 18))),
        ("addresses of letters", Box::new(|n| "<a@".repeat(n / 6) + &"b".repeat(n / 2))),
        ("destinations", Box::new(|n| "[a](<b".repeat(n / 6))),
        ("titles", Box::new(|n| "[a](b \"".repeat(n / 7))),
        ("titles in turn", Box::new(|n| "[a](b '\"(".repeat(n / 9))),
        ("definitions begun", Box::new(|n| "[a]: b \"\n".repeat(n / 9))),
        ("names begun", Box::new(|n| "[a".repeat(n / 2) + "]: b")),
        ("brackets of a destination", Box::new(|n| "[a](".to_string() + &"(".repeat(n))),
        ("tags with quotes", Box::new(|n| "<a b=\"".repeat(n / 6) + &"<a b='".repeat(n / 6))),
        ("heading signs", Box::new(|n| "# ".to_string() + &"#".repeat(n) + "a")),
        ("lines of a comment", Box::new(|n| "a <!--\n".to_string() + &"1. b\n".repeat(n / 5) + "-->")),
        ("html lines", Box::new(|n| "<!--\n".to_string() + &"a\n".repeat(n / 2))),
        ("hard ends", Box::new(|n| "a\\\n".repeat(n / 3))),
        ("spaces", Box::new(|n| "a".to_string() + &" ".repeat(n) + "b")),
        ("spaces in turn", Box::new(|n| "a **".repeat(n / 4))),
        ("numbers", Box::new(|n| "&#1;".repeat(n / 4))),
        ("strong words and links", Box::new(|n| "**a** [b](c)\n\n".repeat(n / 14))),
        ("coloured words", Box::new(|n| "---\nwrite: 1\n---\n".to_string() + &"[".repeat(n / 16) + "a" + &"]{color=#102030}".repeat(n / 16))),
        ("lines", Box::new(|n| "a\n".repeat(n / 2))),
        ("paragraphs", Box::new(|n| "a\n\n".repeat(n / 3))),
        ("empty lines", Box::new(|n| "\n".repeat(n))),
        ("tabs", Box::new(|n| "\t".repeat(n))),
        ("underlines", Box::new(|n| "a\n=\n".repeat(n / 4))),
        ("fences", Box::new(|n| "```\n".repeat(n / 4))),
        ("html", Box::new(|n| "<div>\n\n".repeat(n / 7))),
    ];
    let count: usize = std::env::var("MIND_SIZE").ok().and_then(|size| size.parse().ok()).unwrap_or(20_000);
    let took = |text: &str| {
        let from = std::time::Instant::now();
        let mut document = read(text);
        let read = from.elapsed();
        for paragraph in &mut document.paragraphs { paragraph.origin = None; }
        document.source = Source::default();
        let written = writing::write(&document);
        let page = hypertext::page(&document, "a");
        // One paragraph changed in the middle of the file.
        let mut document = blocks::read(text).unwrap();
        let middle = document.paragraphs.len() / 2;
        document.paragraphs[middle].origin = None;
        let changed = writing::write(&document);
        (read.as_secs_f64(), from.elapsed().as_secs_f64(), written.lost.or(changed.lost), page.len())
    };
    let mut slow = Vec::new();
    for (name, text) in &texts {
        let (small, large) = (text(count), text(count * 4));
        let a = took(&small);
        let b = took(&large);
        if std::env::var("MIND_SIZE").is_ok() { println!("{name:24} read {:8.1} {:8.1} ms, all {:8.1} {:8.1} ms, lost {:?} {:?}, page {}", a.0 * 1e3, b.0 * 1e3, a.1 * 1e3, b.1 * 1e3, a.2, b.2, b.3); }
        // Four times the text takes four times as long; sixteen would be a square.
        if b.1 > a.1 * 10.0 && b.1 > 0.2 { slow.push(format!("{name}: {:.3} s, then {:.3} s", a.1, b.1)); }
    }
    assert!(slow.is_empty(), "{slow:?}");
}

/// Files of anyone's, whose names MIND_FILES holds, a line each: read, left as they were, written anew with nothing lost.
#[test]
#[ignore]
fn files_are_left_as_they_were_and_written_anew() {
    let list = std::fs::read_to_string(std::env::var("MIND_FILES").expect("MIND_FILES names a list of files")).unwrap();
    let (mut files, mut bytes, mut slow, mut same) = (0, 0, 0.0f64, 0);
    for (nth, name) in list.lines().enumerate() {
        let Ok(text) = std::fs::read_to_string(name) else { continue };
        let from = std::time::Instant::now();
        let mut document = match blocks::read(&text) { Ok(document) => document, Err(error) => { println!("{name}: {error}"); continue; } };
        let took = from.elapsed().as_secs_f64();
        // Pages to compare with another program's.
        if let Ok(pages) = std::env::var("MIND_PAGES") { std::fs::write(format!("{pages}/{nth}.html"), Html::new(&document, true).body()).unwrap(); }
        let kept = writing::write(&document);
        assert!(kept.lost.is_none() && (kept.text == text || kept.text.strip_suffix('\n') == Some(&text)), "{name}");
        for paragraph in &mut document.paragraphs { paragraph.origin = None; }
        document.source = Source::default();
        let written = writing::write(&document);
        if let Some(nth) = written.lost { println!("{name}: LOST {nth}: {:?}", document.paragraphs.get(nth)); }
        if text.len() > 5_000_000 { println!("{name}: {} bytes, {} paragraphs, read in {took:.3} s, all in {:.3} s", text.len(), document.paragraphs.len(), from.elapsed().as_secs_f64()); }
        files += 1; bytes += text.len(); slow = slow.max(took / text.len().max(1) as f64);
        same += usize::from(written.text == text);
    }
    println!("{files} files, {bytes} bytes; the slowest read takes {:.0} ns a byte; {same} files are the same written anew", slow * 1e9);
}

/// Shows how a text is read: MIND_TEXT.
#[test]
#[ignore]
fn shown() { if let Ok(text) = std::env::var("MIND_TEXT") { let document = read(&text.replace("\\n", "\n")); for paragraph in &document.paragraphs { println!("{paragraph:?}"); } println!("{:?}", document.things); } }

#[test]
#[ignore]
fn examples_of_the_specification() {
    let text = std::fs::read_to_string(std::env::var("MIND_COMMONMARK").expect("MIND_COMMONMARK names spec.json")).unwrap();
    // The file is a list of objects of plain members: taken apart by hand.
    let (mut right, mut wrong, mut again, mut moved) = (0, Vec::new(), Vec::new(), Vec::new());
    for part in text.split("\"markdown\": \"").skip(1) {
        let string = |from: &str| { let mut end = 0; let bytes = from.as_bytes(); while bytes[end] != b'"' { end += 1 + usize::from(bytes[end] == b'\\'); } unquoted(&from[..end]) };
        let markdown = string(part);
        let page = string(part.split_once("\"html\": \"").unwrap().1);
        let number: usize = part.split_once("\"example\": ").unwrap().1.split(',').next().unwrap().parse().unwrap();
        let (got, want) = (flat(&body(&markdown)), flat(&page));
        if got == want { right += 1; } else { wrong.push(number); if std::env::var("MIND_SHOW").is_ok_and(|show| show.split(',').any(|n| n == number.to_string()) || show == "all") { println!("EXAMPLE {number}\n{markdown:?}\nWANT {page:?}\nGOT  {:?}\n", body(&markdown)); } }
        let mut document = read(&markdown);
        if writing::write(&document).text != markdown && !markdown.is_empty() { moved.push(number); }
        for paragraph in &mut document.paragraphs { paragraph.origin = None; }
        document.source = Source::default();
        let written = writing::write(&document);
        if let Some(nth) = written.lost { again.push(number); if std::env::var("MIND_SHOW").is_ok_and(|show| show == "again") { println!("EXAMPLE {number} paragraph {nth}\n{markdown:?}\nWROTE {:?}\n{:?}\n", written.text, document.paragraphs.get(nth)); } }
    }
    println!("right {right}, wrong {wrong:?}\nnot written again {again:?}\nnot left as it was {moved:?}");
    assert!(wrong.is_empty() && again.is_empty() && moved.is_empty());
}

fn unquoted(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    let mut high = 0;
    while let Some(c) = chars.next() {
        if c != '\\' { out.push(c); continue; }
        match chars.next().unwrap() {
            'n' => out.push('\n'), 't' => out.push('\t'), 'r' => out.push('\r'), 'b' => out.push('\u{8}'), 'f' => out.push('\u{c}'),
            'u' => { let code = u32::from_str_radix(&chars.by_ref().take(4).collect::<String>(), 16).unwrap(); if (0xD800..0xDC00).contains(&code) { high = code; } else if (0xDC00..0xE000).contains(&code) { out.push(char::from_u32(0x10000 + ((high - 0xD800) << 10) + (code - 0xDC00)).unwrap()); } else { out.push(char::from_u32(code).unwrap()); } }
            c => out.push(c),
        }
    }
    out
}
