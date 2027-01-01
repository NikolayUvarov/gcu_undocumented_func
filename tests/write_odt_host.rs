//! Host tests of `write`'s OpenDocument texts (write/src/odt, 258-APP-0341).
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/write_odt_host.rs -o <out> && <out>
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
#[path = "../write/src/web/mod.rs"]
mod web;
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
#[path = "write_odt_ends.rs"]
mod ended;
#[path = "write_odt_contents.rs"]
mod contents_there;
#[path = "write_odt_boxes.rs"]
mod boxed;
#[path = "write_odt_sheets.rs"]
mod sheeted;
#[path = "write_odt_close.rs"]
mod close_there;
#[path = "write_odt_capitals.rs"]
mod capitals;
#[path = "write_odt_headings.rs"]
mod counted;
#[path = "write_odt_walls.rs"]
mod walled;
#[path = "../write/src/settled.rs"]
mod settled;
#[path = "../write/src/pose.rs"]
mod pose;
#[path = "../write/src/site.rs"]
mod site;
#[path = "../write/src/tables.rs"]
mod tables;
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

use doc::*;
use editing::{Editor, Place};
use random::*;

/// A file read as `write` opens it: with the file itself.
/// No picture is beside the documents.
const NONE: &dyn Fn(&str, usize) -> Option<Vec<u8>> = &|_, _| None;
/// No pages are known.
const NOWHERE: &dyn Fn(&Document) -> Vec<Option<ends::Folio>> = &|_| Vec::new();
fn opened(bytes: &[u8]) -> Result<Document, &'static str> { let mut document = odt::read(bytes)?; document.source.package = bytes.to_vec(); Ok(document) }

/// The parts of a file, by their names.
fn part(bytes: &[u8], name: &str) -> String { String::from_utf8(package::Files::open(bytes, 1 << 26, "broken").unwrap().read(name).unwrap().unwrap()).unwrap() }

/// A file with some of its parts said otherwise.
fn with(bytes: &[u8], parts: &[(&str, &str)]) -> Vec<u8> {
    let files = package::Files::open(bytes, 1 << 26, "broken").unwrap();
    let mut out = deflate::Archive::new(None);
    for entry in files.archive.entries().filter(|entry| !entry.is_dir() && !parts.iter().any(|(name, _)| *name == entry.name)) { out.file(entry.name, false); out.write(&files.read(entry.name).unwrap().unwrap()); }
    for (name, text) in parts { out.file(name, true); out.write(text.as_bytes()); }
    out.finish()
}
/// A file with this in its text.
fn holding(body: &str) -> Vec<u8> {
    let empty = odt::write(&Document { paragraphs: vec![Paragraph::default()], ..Document::default() }, None, NONE, NOWHERE).unwrap().bytes;
    let content = part(&empty, "content.xml");
    let at = content.find("<office:text>").unwrap() + 13;
    with(&empty, &[("content.xml", &[&content[..at], body, &content[content.find("</office:text>").unwrap()..]].concat())])
}

/// Made by LibreOffice 24.2.7 of tests/data/write/libreoffice.fodt.
const SAMPLE: &str = "tests/data/write/libreoffice.odt";

#[test]
fn a_file_of_libreoffice_is_read() {
    let bytes = std::fs::read(SAMPLE).unwrap();
    let document = opened(&bytes).unwrap();
    let kept = |what: &str, words: &str| document.things.iter().any(|thing| matches!(thing, Thing::Kept(kept) if kept.what == what && kept.words == words));
    assert!(kept("place", "") && !kept("change", "") && kept("frame", "In a frame") && kept("section", "Columns") && kept("field", "1/2/26"));
    assert!(document.source.beside.is_empty() && document.source.dressed);
    assert!(document.source.fragile.is_empty());
    // What only such files have is left out, for the rest to be looked at.
    assert_eq!(talks(&document), ["\"\u{fffc}\" [A 2026-01-02T03:04:05 \"Is it?\"]"]);
    let plain = bare(document.loosened(false));
    let lines: Vec<String> = all(&plain).into_iter().enumerate().filter(|(nth, _)| !matches!(nth, 1..=3)).map(|(_, line)| line).collect();
    assert_eq!(lines, [
        "Title Own page false [] \"A sample\"",
        "Body Own page false [] \"The first in two columns.\"",
        "Body Own page false [] \"The second in two columns.\"",
        "Body Own page false [item 2 of 1 from Some(1) loose true ticked None .list sign=\"%n)\"] \"one\"",
        "Body Own page false [item 2 of 1 from Some(1) loose true ticked None .list sign=\"%n)\", item 4 of 3 from None loose true ticked None .list sign=\"–\"] \"within one\"",
        "Body Own page false [item 5 of 1 from Some(1) loose true ticked None .list sign=\"%n)\"] \"two\"",
        "Body Own line=100% page false [cell 0:0 of 6 1x2 head false Own columns=42.3,28.2,56.4mm lines=0.5pt,#000000 background=#eeeeee room=1.3,1.3,1.3,1.3mm] \"across two\"",
        "Body Own line=100% page false [cell 0:2 of 6 2x1 head false Own columns=42.3,28.2,56.4mm lines=0.5pt,#000000 background=#eeeeee room=1.3,1.3,1.3,1.3mm] \"down two\"",
        "Body Own line=100% page false [cell 1:0 of 6 1x1 head false Own columns=42.3,28.2,56.4mm lines=0.5pt,#000000 background=#eeeeee room=1.3,1.3,1.3,1.3mm] \"a\"",
        "Body Own line=100% page false [cell 1:1 of 6 1x1 head false Own columns=42.3,28.2,56.4mm lines=0.5pt,#000000 background=#eeeeee room=1.3,1.3,1.3,1.3mm] \"b\"",
        "Body Own line=100% page false [cell 1:1 of 6 1x1 head false Own columns=42.3,28.2,56.4mm lines=0.5pt,#000000 background=#eeeeee room=1.3,1.3,1.3,1.3mm] \"c\"",
        "Heading(1) Own page true [] \"The second part\"",
        "Body Own page false [quote 7] \"Said by somebody.\"",
        "Code Own page false [] \"fn main() {\\n    x;\\n}\"",
        "Body Own page false [] \"The end, on page \" | \"\u{fffc}\" Count(Page) | \".\"",
        "Body Own page false [note 9] \"What it says.\"",
        "Body Own line=100% tabs=85mm:center,170mm:right page false [page-head] \"The head of the page\"",
    ].map(String::from));
    assert_eq!(said(&plain, 2), "Body Own page false [] \"Words, \" | \"bold ones\" 1 | \", \" | \"small red ones\" ink [192, 0, 0] | \" and \" | \"a link\" Link { to: \"https://example.org/a\", title: \"\" } | \", a note\" | \"\u{fffc}\" Note(\"1\") | \", \" | \"words put in later\" +A | \" and a field: 1/2/26.\"");
    assert!(said(&plain, 3).starts_with("Body Centre left=12.7mm page false [] \"In the middle of the page"));
}

#[test]
fn what_nobody_changed_stays_as_it_is() {
    let bytes = std::fs::read(SAMPLE).unwrap();
    let mut document = opened(&bytes).unwrap();
    let same = odt::write(&document, Some(((2026, 12, 25), 3661)), NONE, NOWHERE).unwrap();
    assert!(same.lost.is_none() && same.left.is_empty());
    for name in ["content.xml", "styles.xml", "settings.xml", "manifest.rdf"] { assert_eq!(part(&same.bytes, name), part(&bytes, name), "{name}"); }
    // The picture of the first page is of the old text.
    let files = package::Files::open(&same.bytes, 1 << 26, "broken").unwrap();
    assert!(!files.has("Thumbnails/thumbnail.png") && !part(&same.bytes, "META-INF/manifest.xml").contains("humbnail"));
    assert_eq!(files.archive.entries().next().map(|entry| (entry.name.to_string(), entry.method)), Some(("mimetype".into(), 0)));
    let meta = part(&same.bytes, "meta.xml");
    assert!(meta.contains("<dc:date>2026-12-25T01:01:01</dc:date>") && meta.contains("<meta:generator>MIND Core write</meta:generator>") && meta.contains("<dc:title>A sample</dc:title>") && !meta.contains("statistic"), "{meta}");
    // A word more in one paragraph: the other ones, the comment in it and its styles are the same.
    let old = part(&bytes, "content.xml");
    let p = &mut document.paragraphs[3];
    p.rich.push(" More.", Look::default());
    p.origin = None;
    let new = part(&kept(&document).unwrap(), "content.xml");
    let at = old.find(" of the page, and a frame").unwrap();
    let begins = old[..at].rfind("<text:p text:style-name=\"P1\">").unwrap();
    assert!(new.contains(&old[..begins]) || new.contains("<style:style style:name=\"W"), "{new}");
    assert!(new.contains("</draw:frame>. More.</text:p>") && new.contains("<text:p>Is it?</text:p>") && new.contains("<text:p text:style-name=\"P1\">In the middle"), "{new}");
    assert_eq!(new[new.find("<text:section").unwrap()..], old[old.find("<text:section").unwrap()..]);
}

#[test]
fn what_changes_is_written_with_what_the_file_has() {
    let document = opened(&std::fs::read(SAMPLE).unwrap()).unwrap();
    for seed in 1..=rounds(400) {
        let mut other = document.clone();
        changed(&mut other, &mut Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1));
        if let Err(why) = kept(&other) { for (nth, line) in all(&other.clone().loosened(false)).iter().enumerate() { println!("{nth:3} {line}"); } panic!("seed {seed}: {why}\n{}", part(&odt::write(&other, None, NONE, NOWHERE).unwrap().bytes, "content.xml").split("<office:text").nth(1).unwrap()); }
    }
}

#[test]
fn a_document_of_ours_says_what_it_leaves_out() {
    let text = "---\ntitle: A\n---\n\n# Head\n\nA [link](#head) and [^1] twice[^1].\n\n```rust\nx\n```\n\n<div>\n\n> - a\n\n[^1]: Note\n\n    | a |\n    |---|\n    | b |\n";
    let document = blocks::read(text).unwrap();
    let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
    assert!(written.lost.is_none());
    let mut left: Vec<String> = written.left.into_iter().map(|(what, count)| format!("{count} {what}")).collect();
    left.sort();
    assert_eq!(left, ["1 blocks of HTML, which become a program's text", "1 quotes around more than plain paragraphs", "1 second signs of one note, which become its number", "1 tables in notes, which become their words", "1 the languages of programs' texts", "1 what the file says of itself at its beginning"]);
    let content = part(&written.bytes, "content.xml");
    assert!(content.contains("<text:bookmark text:name=\"head\"/>Head</text:h>") && content.contains("xlink:href=\"#head\""), "{content}");
    // A document with nothing in it.
    let empty = odt::write(&Document { paragraphs: vec![Paragraph::default()], ..Document::default() }, None, NONE, NOWHERE).unwrap();
    assert!(empty.lost.is_none() && empty.left.is_empty());
    assert_eq!(all(&odt::read(&empty.bytes).unwrap().loosened(false)), ["Body Own page false [] "]);
}

#[test]
fn files_of_other_programs() {
    // The signs of an item that are not the list's, spaces around marks, cells without those they cover, rows that repeat.
    let list = "<text:list xmlns:x=\"y\"><text:list-item><text:p>a <text:bookmark text:name=\"b\"/> b</text:p></text:list-item></text:list>";
    let table = "<table:table><table:table-column table:number-columns-repeated=\"3\"/><table:table-row><table:table-cell table:number-columns-spanned=\"2\"><text:p>wide</text:p></table:table-cell><table:table-cell><text:p>c</text:p></table:table-cell></table:table-row><table:table-row table:number-rows-repeated=\"2\"><table:table-cell table:number-columns-repeated=\"3\"><text:p>x</text:p></table:table-cell></table:table-row></table:table>";
    let bytes = holding(&[list, table].concat());
    let document = opened(&bytes).unwrap();
    assert_eq!(document.paragraphs[0].text(), "a \u{fffc}b");
    let cells: Vec<(u32, u16, u16, &str)> = document.paragraphs.iter().filter_map(|p| match p.within.first() { Some(Frame::Cell(cell)) => Some((cell.row, cell.column, cell.across, p.text())), _ => None }).collect();
    assert_eq!(cells, [(0, 0, 2, "wide"), (0, 2, 1, "c"), (1, 0, 1, "x"), (1, 1, 1, "x"), (1, 2, 1, "x"), (2, 0, 1, "x"), (2, 1, 1, "x"), (2, 2, 1, "x")]);
    // A cell that says it goes further down than the table.
    let deep = opened(&holding("<table:table><table:table-column table:number-columns-repeated=\"2\"/><table:table-row><table:table-cell table:number-rows-spanned=\"9\"><text:p>a</text:p></table:table-cell><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row></table:table>")).unwrap();
    assert_eq!(deep.paragraphs.iter().map(|p| match p.within[..] { [Frame::Cell(cell)] => (cell.row, cell.down), _ => panic!() }).collect::<Vec<_>>(), [(0, 1), (0, 1)]);
    // A numbered list in one with signs says that it begins at 1.
    let lists = files::read(b"- a\n  1. b\n- c\n  1. d\n").unwrap().0;
    assert_eq!(part(&odt::write(&lists, None, NONE, NOWHERE).unwrap().bytes, "content.xml").matches("text:start-value=\"1\"").count(), 2);
    // Other names for the spaces of names, as Python's ElementTree writes them.
    let sample = std::fs::read(SAMPLE).unwrap();
    let others = |text: String| { let mut text = text; for (nth, name) in ["office", "text", "style", "table", "fo", "xlink", "svg", "draw"].iter().enumerate() { text = text.replace(&format!("<{name}:"), &format!("<ns{nth}:")).replace(&format!("</{name}:"), &format!("</ns{nth}:")).replace(&format!(" {name}:"), &format!(" ns{nth}:")).replace(&format!("xmlns:{name}="), &format!("xmlns:ns{nth}=")); } text };
    let (content, styles) = (others(part(&sample, "content.xml")), others(part(&sample, "styles.xml")));
    assert!(content.contains("<ns1:p ns1:style-name"));
    let other = opened(&with(&sample, &[("content.xml", &content), ("styles.xml", &styles)])).unwrap();
    assert_eq!(all(&other), all(&odt::read(&sample).unwrap()));
    let mut other = other;
    other.paragraphs[0].origin = None;
    other.paragraphs[0].rich.push("!", Look::default());
    let written = kept(&other).unwrap();
    assert_eq!(part(&written, "content.xml").replace("A sample!<", "A sample<"), part(&sample, "content.xml"));
    // A part of the file where nothing was changed keeps these names.
    assert_eq!(part(&written, "styles.xml"), styles);
    let written = odt::write(&opened(&with(&sample, &[("content.xml", &content), ("styles.xml", &styles)])).unwrap(), None, NONE, NOWHERE).unwrap();
    assert_eq!(["content.xml", "styles.xml"].map(|name| part(&written.bytes, name)), [content, styles]);
    // And what is refused.
    let refused = |bytes: &[u8]| odt::read(bytes).err();
    assert_eq!(refused(b"PK\x03\x04 and no more"), Some("this is no whole .odt file"));
    assert_eq!(refused(&sample[..sample.len() - 40]), Some("this is no whole .odt file"));
    for (kind, why) in [("spreadsheet", "this is a workbook, which calc opens"), ("presentation", "this is a file of another kind than a text")] { assert_eq!(refused(&with(&sample, &[("mimetype", &format!("application/vnd.oasis.opendocument.{kind}"))])), Some(why)); }
    assert_eq!(refused(&with(&sample, &[("META-INF/manifest.xml", "<m><manifest:file-entry><manifest:encryption-data/></manifest:file-entry></m>")])), Some("the file is locked with a password"));
    assert_eq!(refused(&with(&sample, &[("content.xml", "<office:document-content><office:body><office:text><text:p>a</text:h>")])), Some("the file is damaged"));
    assert_eq!(refused(&holding(&"<text:list><text:list-item>".repeat(500))), Some("the file is nested too deep"));
    assert_eq!(refused(&holding("<table:table><table:table-row table:number-rows-repeated=\"4000000000\"><table:table-cell table:number-columns-repeated=\"60000\"/></table:table-row></table:table>")), Some("the file has too large a table"));
}

/// A paragraph of a style that begins a page may say that it does not, and one may begin a page by a style that is not its kind's.
#[test]
fn pages_begin_as_styles_and_paragraphs_say() {
    let empty = holding("");
    let page = |name: &str, parent: &str, more: &str, says: &str| format!("<style:style style:name=\"{name}\" style:family=\"paragraph\" style:parent-style-name=\"{parent}\"{more}><style:paragraph-properties fo:break-before=\"{says}\"/></style:style>");
    let styles = part(&empty, "styles.xml").replace("</office:styles>", &(page("New", "", " style:default-outline-level=\"1\"", "page") + &page("Other", "", "", "page") + "</office:styles>"));
    let body: String = [("h", "New", "one"), ("h", "P1", "two"), ("p", "Other", "three"), ("h", "New", "four"), ("p", "P2", "five"), ("p", "", "six, the most of the text, which begins no page of its own")].iter().map(|(tag, style, words)| format!("<text:{tag} text:style-name=\"{style}\"{}>{words}</text:{tag}>", if *tag == "h" { " text:outline-level=\"1\"" } else { "" })).collect();
    let content = part(&holding(&body), "content.xml").replacen("<office:automatic-styles>", &("<office:automatic-styles>".to_string() + &page("P1", "New", "", "auto") + &page("P2", "Other", "", "auto")), 1);
    let document = opened(&with(&empty, &[("styles.xml", &styles), ("content.xml", &content)])).unwrap();
    let begins = |document: &Document| document.paragraphs.iter().map(|p| crate::usual::begins(&document.styles, p)).collect::<Vec<_>>();
    assert_eq!((begins(&document), document.styles.of(crate::styles::HEADING).page, document.styles.of(crate::styles::BODY).page), (vec![true, false, true, true, false, false], true, false));
    for format in [Format::Odt, Format::Markdown] {
        let mut other = document.clone();
        for paragraph in &mut other.paragraphs { paragraph.origin = None; }
        let bytes = if format == Format::Odt { kept(&other).unwrap() } else { writing::write(&other).text.into_bytes() };
        assert_eq!(begins(&files::read(&bytes).unwrap().0), [true, false, true, true, false, false]);
    }
    let mut other = document.clone();
    for (nth, own, page) in [(0, Some(false), false), (1, None, false), (2, None, false), (4, None, true)] { (other.paragraphs[nth].own.page, other.paragraphs[nth].page, other.paragraphs[nth].origin) = (own, page.into(), None); }
    let bytes = kept(&other).unwrap();
    assert_eq!(begins(&opened(&bytes).unwrap()), [false, true, false, true, true, false]);
    // What it says no more is that of its style with a name.
    let new = part(&bytes, "content.xml");
    assert!(new.contains("<text:h text:style-name=\"New\" text:outline-level=\"1\">two") && new.contains("<text:p text:style-name=\"Other\">five"), "{new}");
}

/// What the worker answers is the document it read; anything else that comes is refused, or can be shown and written.
#[test]
fn a_reader_is_not_trusted() {
    let sample = std::fs::read(SAMPLE).unwrap();
    let there = |read: Result<wire::Read, String>| { let bytes = wire::put(&read); assert_eq!(format!("{:?}", wire::take(&bytes)), format!("{read:?}")); bytes };
    assert_eq!(wire::take(&wire::put(&Err("it is not whole".into()))).err().unwrap(), "it is not whole");
    for none in [&[][..], &[0], &[2], &[1, 0], &[0, 2, 7, 7]] { assert_eq!(wire::take(none).err().unwrap(), "its reader answered with something that is no document"); }
    there(files::read("\u{417}\u{430}\u{43c}\u{435}\u{442}\u{43a}\u{438}\n".encode_utf16().flat_map(u16::to_le_bytes).fold(vec![0xFF, 0xFE], |mut all, byte| { all.push(byte); all }).as_slice()));
    let mut good = 0;
    for seed in 1..=rounds(300) {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let bytes = match seed % 3 { 0 => sample.clone(), 1 => odt::write(&any(seed), None, NONE, NOWHERE).unwrap().bytes, _ => writing::write(&any(seed)).text.into_bytes() };
        let mut answer = there(files::read(&bytes));
        for _ in 0..1 + dice.roll(4) {
            let at = dice.roll(answer.len());
            match dice.roll(5) { 0 => { answer.remove(at); } 1 => answer.insert(at, dice.roll(256) as u8), 2 => answer[at] = answer[at].wrapping_add(1), 3 => answer[at] = dice.roll(256) as u8, _ => { let to = (at + dice.roll(40)).min(answer.len()); answer.drain(at..to); } }
            if answer.is_empty() { break; }
        }
        let Ok((mut document, _)) = wire::take(&answer) else { continue };
        good += 1;
        if document.source.format == Format::Odt { document.source.package = bytes; }
        for format in [Format::Odt, Format::Docx, Format::Markdown] { let _ = files::written(&document, format, None, NONE, NOWHERE); }
        let mut editor = Editor::new(document);
        for _ in 0..20 {
            let paragraph = dice.roll(editor.document.paragraphs.len());
            editor.go(Place { paragraph, at: 0 }, false);
            let _ = match dice.roll(8) { 0 => editor.typed('a'), 1 => editor.enter(), 2 => editor.erase(false, false), 3 => editor.change_table(tables::Cells::Below), 4 => editor.quote(), 5 => editor.list(containers::List::Boxes), 6 => editor.indent(true), _ => editor.erase(true, false) };
        }
        while editor.undo(false) {}
        let _ = files::written(&editor.document, Format::Odt, None, NONE, NOWHERE);
    }
    assert!(good > 20, "{good}");
}

#[test]
fn broken_files_end_nothing() {
    let sample = std::fs::read(SAMPLE).unwrap();
    let (content, styles) = (part(&sample, "content.xml"), part(&sample, "styles.xml"));
    let mut good = 0;
    for seed in 1..=rounds(400) {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut broken = |text: &str| broken(&mut dice, text);
        let bytes = if seed % 3 == 0 { with(&sample, &[("styles.xml", &broken(&styles))]) } else { with(&sample, &[("content.xml", &broken(&content))]) };
        let Ok(document) = opened(&bytes) else { continue };
        good += 1;
        let mut anew = document.clone();
        for paragraph in &mut anew.paragraphs { paragraph.origin = None; }
        for document in [document, anew] { let _ = odt::write(&document, None, NONE, NOWHERE); }
    }
    assert!(good > 20, "{good}");
}

/// MIND_SIZE: how many bytes of text; the times of reading and writing.
#[test]
#[ignore]
fn a_large_one() {
    let size: usize = std::env::var("MIND_SIZE").ok().and_then(|size| size.parse().ok()).unwrap_or(2_000_000);
    let text = "Some words of a paragraph with **bold ones** and *others*, long enough to be one as they are.\n\n- an item\n- another\n\n".repeat(size / 120);
    let document = blocks::read(&text).unwrap();
    let timed = |what: &str, begun: std::time::Instant| println!("{what}: {} ms", begun.elapsed().as_millis());
    let begun = std::time::Instant::now();
    let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
    timed("written", begun);
    assert_eq!(written.left.iter().any(|(what, _)| what == office::LONG), odt::read(&written.bytes).is_err());
    if !written.left.is_empty() { return; }
    println!("{} paragraphs, {} bytes, content {} bytes, lost {:?}", document.paragraphs.len(), written.bytes.len(), part(&written.bytes, "content.xml").len(), written.lost);
    let begun = std::time::Instant::now();
    let mut again = opened(&written.bytes).unwrap();
    timed("read", begun);
    let begun = std::time::Instant::now();
    assert!(odt::write(&again, None, NONE, NOWHERE).unwrap().lost.is_none());
    timed("left as it is", begun);
    let nth = again.paragraphs.len() / 2;
    again.paragraphs[nth].rich.push("x", Look::default());
    again.paragraphs[nth].origin = None;
    let begun = std::time::Instant::now();
    assert!(odt::write(&again, None, NONE, NOWHERE).unwrap().lost.is_none());
    timed("one word more", begun);
}

const ANN: &str = "<office:annotation office:name=\"a\" loext:resolved=\"false\"><dc:creator>Ann</dc:creator><dc:date>2026-01-02T03:04:05.120000000</dc:date><meta:creator-initials>A</meta:creator-initials><text:p>Is <text:span text:style-name=\"T1\">it</text:span>?</text:p><text:list><text:list-item><text:p>Really <text:s text:c=\"2\"/>&amp; so</text:p></text:list-item></text:list></office:annotation>";
const BOB: &str = "<office:annotation office:name=\"b\" loext:parent-name=\"a\" loext:resolved=\"false\"><dc:creator>Bob</dc:creator><dc:date>2026-01-03T03:04:05</dc:date><text:p>Yes</text:p></office:annotation>";
const CARL: &str = "<office:annotation><dc:date>0000-00-00T00:00:00</dc:date><text:p/></office:annotation>";
/// The words of a file with a comment that has an answer, and with one at a place.
fn discussed(body: &str) -> Vec<u8> {
    let bytes = holding(body);
    let content = part(&bytes, "content.xml").replacen("<office:document-content ", "<office:document-content xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" ", 1);
    with(&bytes, &[("content.xml", &content)])
}

#[test]
fn what_is_said_of_a_file_changes_only_there() {
    // LibreOffice has the last one that begins first.
    let bytes = discussed(&["<text:p text:style-name=\"Text_20_body\">One ", BOB, ANN, "two<office:annotation-end office:name=\"a\"/><office:annotation-end office:name=\"b\"/><office:annotation-end office:name=\"none\"/> three</text:p><text:p text:style-name=\"Text_20_body\">Fo", CARL, "ur</text:p>"].concat());
    let document = opened(&bytes).unwrap();
    let (first, second) = ("\"two\" [Ann 2026-01-02T03:04:05 \"Is it?\\nReally   & so\"][Bob 2026-01-03T03:04:05 \"Yes\"]", "\"\u{fffc}\" [  \"\"]");
    assert_eq!(talks(&document), [first, second]);
    let old = part(&bytes, "content.xml");
    assert_eq!(part(&kept(&document).unwrap(), "content.xml"), old);
    // An end without a beginning goes with the first change of its paragraph.
    let old = old.replace("<office:annotation-end office:name=\"none\"/>", "");
    let (id, other, eve) = (*document.comments.keys().next().unwrap(), *document.comments.keys().last().unwrap(), Remark::new("Eve", "2026-12-26T10:00:00", " No\nnever  so"));
    let done = |change: &dyn Fn(&mut Editor)| -> (String, Vec<String>) { let mut editor = Editor::new(document.clone()); change(&mut editor); let now = kept(&editor.document).unwrap(); let again = odt::read(&now).unwrap(); assert_eq!(talks(&again), talks(&editor.document)); (part(&now, "content.xml"), talks(&again)) };
    // Settled: that is said of each of them, and nothing else.
    let (text, _) = done(&|editor| editor.settle(id, true).unwrap());
    assert_eq!(text, old.replace("loext:resolved=\"false\"", "loext:resolved=\"true\""));
    // Answered, after the answer that is there.
    let new = "<office:annotation xmlns:dc=\"http://purl.org/dc/elements/1.1/\" office:name=\"comment1\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" loext:parent-name=\"a\"><dc:creator>Eve</dc:creator><dc:date>2026-12-26T10:00:00</dc:date><text:p><text:s/>No</text:p><text:p>never <text:s/>so</text:p></office:annotation>";
    let (text, said) = done(&|editor| editor.answer(id, eve.clone()).unwrap());
    assert_eq!(text, old.replace(ANN, &[ANN, new].concat()).replace("<office:annotation-end office:name=\"b\"/>", "<office:annotation-end office:name=\"b\"/><office:annotation-end office:name=\"comment1\"/>"));
    assert_eq!(said, [&first.replace("\"Yes\"]", "\"Yes\"][Eve 2026-12-26T10:00:00 \" No\\nnever  so\"]"), second]);
    // Other words, and an answer to one that had no name.
    let (text, _) = done(&|editor| editor.reword(id, 1, "Yes!", "2026-12-26T10:00:00").unwrap());
    assert!(text.contains(ANN) && text.contains(CARL) && !text.contains(BOB) && text.contains("office:name=\"b\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" loext:parent-name=\"a\"><dc:creator>Bob</dc:creator>"), "{text}");
    let (text, _) = done(&|editor| editor.answer(other, eve.clone()).unwrap());
    assert!(text.contains(ANN) && text.contains(BOB) && text.contains(&["Fo", &CARL.replace("<office:annotation>", "<office:annotation office:name=\"comment1\">"), &new.replace("comment1", "comment2").replace("\"a\"", "\"comment1\""), "ur"].concat()), "{text}");
    // Taken out, and all of them.
    let (text, said) = done(&|editor| assert_eq!(editor.uncomment(Some(id)), 1));
    assert!(!text.contains("Ann") && !text.contains("Bob") && !text.contains("annotation-end") && text.contains(CARL), "{text}");
    assert_eq!(said, [second]);
    let (text, _) = done(&|editor| assert_eq!(editor.uncomment(None), 2));
    assert!(!text.contains("office:annotation"), "{text}");
}

/// What was done to words and to ends of paragraphs, as LibreOffice has it: words that were taken out stand beside the text.
#[test]
fn changes_are_read_and_written() {
    let hand = |who: &str| format!("<office:change-info><dc:creator>{who}</dc:creator><dc:date>2026-12-26T10:00:00</dc:date></office:change-info>");
    let region = |id: &str, inside: &str| format!("<text:changed-region xml:id=\"{id}\" text:id=\"{id}\">{inside}</text:changed-region>");
    let gone = |who: &str, inside: &str| format!("<text:deletion>{}{inside}</text:deletion>", hand(who));
    let came = |who: &str| format!("<text:insertion>{}</text:insertion>", hand(who));
    let mark = |what: &str, id: &str| format!("<text:{what} text:change-id=\"{id}\"/>");
    let ahead = [
        "<text:tracked-changes text:track-changes=\"false\">".to_string(),
        region("a", &gone("Bob", "<text:p>three</text:p>")), region("b", &came("Ann")), region("c", &(gone("Bob", "<text:h text:outline-level=\"1\">d</text:h><text:p>between</text:p><text:p>e</text:p>") + &came("Ann"))),
        region("d", &gone("Eve", "<text:p/><text:p/>")), region("e", &format!("<text:format-change>{}</text:format-change>", hand("Eve"))),
        "</text:tracked-changes>".into(),
    ].concat();
    // A field in what was taken out says nothing of who did it.
    let fields = opened(&holding(&["<text:tracked-changes>", &region("a", &gone("Bob", "<text:p>x<text:creator>Tom</text:creator><text:date>1/2/26</text:date></text:p>")), "</text:tracked-changes><text:p>a", &mark("change", "a"), "</text:p>"].concat())).unwrap();
    assert_eq!(fields.paragraphs[0].rich.spans().last().and_then(|(_, look)| fields.change(look.change)?.gone.clone()), Some(Hand { who: "Bob".into(), when: "2026-12-26T10:00:00".into(), moved: false }));
    let blocks = [
        ["<text:p>One", &mark("change-start", "b"), "two</text:p>"].concat(), ["<text:p>more", &mark("change-end", "b"), " and ", &mark("change", "a"), "four</text:p>"].concat(),
        ["<text:p>x", &mark("change", "c"), "y</text:p>"].concat(), "<text:p>Nothing</text:p>".into(), ["<text:p>f", &mark("change", "d"), "g", &mark("change-start", "e"), "h", &mark("change-end", "e"), "</text:p>"].concat(),
    ];
    let document = opened(&holding(&(ahead.clone() + &blocks.concat()))).unwrap();
    assert!(document.source.beside.iter().any(|(what, count)| what.starts_with("changes of how words") && *count == 1) && document.source.fragile.is_empty());
    let lines = [
        "Body Own page false [] \"One\" | \"two\" +Ann end +Ann", "Body Own page false [] \"more\" +Ann | \" and \" | \"three\" -Bob | \"four\"",
        "Heading(1) Own page false [] \"x\" | \"d\" +Ann -Bob end +Ann -Bob", "Body Own page false [] \"between\" +Ann -Bob end +Ann -Bob", "Body Own page false [] \"e\" +Ann -Bob | \"y\"",
        "Body Own page false [] \"Nothing\"", "Body Own page false [] \"f\" end -Eve",
    ];
    // Words left before what was taken out have the paragraph's own style, which is no heading here.
    let mut plain = bare(document.clone());
    for paragraph in &mut plain.paragraphs { paragraph.own = Default::default(); }
    let read = all(&plain);
    for (nth, line) in lines.iter().enumerate().filter(|(nth, _)| *nth != 2) { assert_eq!(read[nth], *line); }
    assert_eq!(read[2], lines[2].replace("Heading(1)", "Body"));
    assert!(read[7].starts_with("Body Own page false [] \"g\" | \"\u{fffc}\" Kept("), "{}", read[7]);
    let content = |document: &Document| { let written = odt::write(document, None, NONE, NOWHERE).unwrap(); assert!(written.lost.is_none() && written.left.is_empty(), "{:?} {:?}", written.lost, written.left); part(&written.bytes, "content.xml") };
    assert_eq!(content(&document), document.source.text);
    // One block more is another one: those that what was done goes over stay, and so do all changes whose marks are there.
    let with = |nth: usize| { let mut other = document.clone(); other.paragraphs[nth].origin = None; other.paragraphs[nth].rich.push("!", Look::default()); content(&other) };
    let text = with(5);
    for block in blocks.iter().filter(|block| !block.contains("Nothing")) { assert!(text.contains(block), "{block}\n{text}"); }
    assert!(text.contains(&ahead) && text.contains(">Nothing!</text:p>"), "{text}");
    // The two paragraphs that Ann's words go over are written together; hers have a new name, and the old one goes.
    let text = with(1);
    assert!(!text.contains(&region("b", &came("Ann"))) && !text.contains(&blocks[0]) && !text.contains(&region("a", &gone("Bob", "<text:p>three</text:p>"))) && text.contains(&blocks[2]) && text.contains(&blocks[4]), "{text}");
    assert!(text.contains(&region("c", &(gone("Bob", "<text:h text:outline-level=\"1\">d</text:h><text:p>between</text:p><text:p>e</text:p>") + &came("Ann")))), "{text}");
    let new = &text[text.find("</text:tracked-changes>").unwrap()..];
    assert!(new.contains(">One<text:change-start text:change-id=\"ct1\"/>two</text:p>") && new.contains("<text:change-end text:change-id=\"ct1\"/> and <text:change text:change-id=\"ct2\"/>four"), "{new}");
    // None is left once all are accepted; that of a look cannot be taken back.
    for (accept, words) in [(true, "Onetwo/more and four/xy/Nothing/fgh"), (false, "Onemore?/ and threefour/xy/Nothing/f/gh")] {
        let mut editor = Editor::new(document.clone());
        editor.settle_all(accept).unwrap();
        let text = content(&editor.document);
        assert_eq!(text.matches("<text:changed-region").count(), usize::from(!accept), "{text}");
        let said: Vec<String> = editor.document.paragraphs.iter().map(|p| p.rich.text.replace(OBJECT, "")).collect();
        assert_eq!(said.join("/"), words.replace("more?/", ""), "{accept}");
    }
}

/// Files with changes in them that are changed further, block by block.
#[test]
fn files_with_changes_are_changed() {
    for seed in 1..=rounds(400) {
        let bytes = odt::write(&any(seed), None, NONE, NOWHERE).unwrap().bytes;
        let mut other = opened(&bytes).unwrap();
        changed(&mut other, &mut Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1));
        if let Err(why) = kept(&other) { panic!("seed {seed}: {why}\n{}", part(&odt::write(&other, None, NONE, NOWHERE).unwrap().bytes, "content.xml").split("<office:text").nth(1).unwrap()); }
    }
}

/// MIND_FILES, MIND_TO: each file once all changes are accepted, and once they are taken back.
#[test]
#[ignore]
fn files_are_settled() {
    let to = std::env::var("MIND_TO").unwrap();
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let Ok(document) = opened(&std::fs::read(path).unwrap()) else { continue };
        for (accept, name) in [(true, "accept"), (false, "reject")] {
            let mut editor = Editor::new(document.clone());
            let _ = editor.settle_all(accept);
            if accept { assert!(editor.document.same(&changes::accepted(document.clone()))); }
            let written = odt::write(&editor.document, None, NONE, NOWHERE).unwrap();
            if let Some(at) = written.lost { println!("{path} {name}: paragraph {at}\n  WANT {}\n  GOT  {}", said(&odt::fitted(&editor.document).wanted(), at), said(&odt::read(&written.bytes).unwrap(), at)); }
            std::fs::write(format!("{to}/{nth:04}.{name}.odt"), &written.bytes).unwrap();
        }
    }
}

/// What is done to a file where changes are recorded, each step of it written and read again.
#[test]
fn what_is_recorded_is_written() {
    let bytes = std::fs::read(SAMPLE).unwrap();
    let count = opened(&bytes).unwrap().paragraphs.len();
    for nth in 0..count {
        for way in 0..6 {
            let mut editor = Editor::new(opened(&bytes).unwrap());
            assert!(editor.document.recording);
            editor.hand = Hand { who: ["Eve", ""][nth % 2].into(), when: ["2026-12-26T11:00:00", ""][nth % 2].into(), moved: false };
            let end = Place { paragraph: nth, at: editor.document.paragraphs[nth].text().len() };
            // The paragraph, with its end, or with some of those after it, and a letter in its place.
            let to = (nth + [0, 1, 0, 1, 2, 3][way]).min(count - 1);
            let half = editor.document.paragraphs[to].text().char_indices().nth(3).map_or(0, |one| one.0);
            editor.select(Place { at: 0, ..end }, if to == nth { end } else { Place { paragraph: to, at: if way == 1 { 0 } else { half } } });
            let _ = if way % 2 == 0 { editor.typed('x') } else { editor.erase(true, false) };
            if let Err(why) = kept(&editor.document) { panic!("paragraph {nth} way {way}: {why}\n{}", part(&odt::write(&editor.document, None, NONE, NOWHERE).unwrap().bytes, "content.xml").split("<text:tracked-changes").nth(1).unwrap().split("<text:sequence-decls").next().unwrap()); }
        }
    }
}

/// MIND_FILES, MIND_TO: each file once changes are recorded in it, or no longer: nothing else of it is another one.
#[test]
#[ignore]
fn files_are_switched() {
    let (mut all, mut on) = (0, 0);
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let Ok(mut document) = opened(&std::fs::read(path).unwrap()) else { continue };
        document.recording = !document.recording;
        let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
        all += 1;
        on += usize::from(!document.recording);
        let again = opened(&written.bytes);
        let told = again.as_ref().is_ok_and(|again| again.recording == document.recording && again.same(&document));
        if !told || written.lost.is_some() || !written.left.is_empty() { println!("{path}: lost {:?} left {:?} {}", written.lost, written.left, again.err().unwrap_or("")); }
        if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{nth:04}.odt"), &written.bytes).unwrap(); }
    }
    println!("{all} files, {on} of them recorded changes");
}

/// Over blocks and cells, in a note, and names that two of them have.
#[test]
fn comments_stand_where_they_stood() {
    let one = |body: &str| { let document = opened(&discussed(body)).unwrap(); let same = odt::write(&document, None, NONE, NOWHERE).unwrap(); assert!(same.lost.is_none()); assert_eq!(part(&same.bytes, "content.xml"), document.source.text); let mut anew = document.clone(); for p in &mut anew.paragraphs { p.origin = None; } let anew = odt::write(&anew, None, NONE, NOWHERE).unwrap(); assert!(anew.lost.is_none()); assert_eq!(talks(&odt::read(&anew.bytes).unwrap()), talks(&document)); talks(&document) };
    let said = "[Ann 2026-01-02T03:04:05 \"Is it?\\nReally   & so\"]";
    let end = "<office:annotation-end office:name=\"a\"/>";
    assert_eq!(one(&["<text:p>a", ANN, "b</text:p><text:p>c</text:p><text:p>d", end, "e</text:p>"].concat()), [format!("\"b/c/d\" {said}")]);
    assert_eq!(one(&["<table:table><table:table-column table:number-columns-repeated=\"2\"/><table:table-row><table:table-cell><text:p>", ANN, "a</text:p></table:table-cell><table:table-cell><text:p>b", end, "</text:p></table:table-cell></table:table-row></table:table>"].concat()), [format!("\"a/b\" {said}")]);
    assert_eq!(one(&["<text:p>a<text:note text:id=\"n\" text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body><text:p>In ", ANN, "it", end, "</text:p></text:note-body></text:note></text:p>"].concat()), [format!("\"it\" {said}")]);
    let place = format!("\"\u{fffc}\" {said}");
    assert_eq!(one(&["<text:p>a", ANN, "b", ANN, "c</text:p>"].concat()), [place.clone(), place.clone()]);
    assert_eq!(one(&["<text:p>a", ANN, end, "b</text:p>"].concat()), [place]);
}

/// Says where two texts begin to differ.
/// A text with lists, "L" of a style with figures and "l" within another one, "+" those that go on, "I" their items.
fn listed(short: &str) -> Vec<u8> {
    let level = |n: usize| format!("<text:list-level-style-number text:level=\"{n}\" style:num-format=\"1\" style:num-suffix=\".\"><style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"/></text:list-level-style-number>");
    let mut body = String::new();
    let mut ends = Vec::new();
    for word in short.split_whitespace() {
        let (word, count) = (word.trim_end_matches(')'), word.len() - word.trim_end_matches(')').len());
        let (name, start) = word.split_once('=').map_or((word, String::new()), |(name, start)| (name, format!(" text:start-value=\"{start}\"")));
        match name {
            "L(" => { body += "<text:list text:style-name=\"LX\">"; ends.push("</text:list>"); }
            "L+(" => { body += "<text:list text:style-name=\"LX\" text:continue-numbering=\"true\">"; ends.push("</text:list>"); }
            "l(" => { body += "<text:list>"; ends.push("</text:list>"); }
            "I(" => { body += &format!("<text:list-item{start}>"); ends.push("</text:list-item>"); }
            "" => {}
            words => body += &format!("<text:p>{words}</text:p>"),
        }
        for _ in 0..count { body += ends.pop().unwrap(); }
    }
    assert!(ends.is_empty(), "{short}");
    let file = holding(&body);
    let content = part(&file, "content.xml");
    let style = format!("<text:list-style style:name=\"LX\">{}</text:list-style>", (1..=10).map(level).collect::<String>());
    let at = content.find("<office:body>").unwrap();
    let head = content[..at].replace("<office:automatic-styles/>", "").replace("</office:automatic-styles>", "");
    let open = if head.contains("<office:automatic-styles>") { "" } else { "<office:automatic-styles>" };
    with(&file, &[("content.xml", &[&head, open, &style, "</office:automatic-styles>", &content[at..]].concat())])
}
/// Each paragraph with the number it shows.
fn counted(document: &Document, between: &str) -> String {
    let numbers = containers::Numbers::new(document);
    let mut before: &[Frame] = &[];
    let mut out = Vec::new();
    for p in &document.paragraphs {
        let signs: String = p.within[shared(before, &p.within)..].iter().filter_map(|frame| if let Frame::Item(item) = frame { numbers.of(item.item) } else { None }).map(|number| format!("{number}.")).collect();
        out.push(signs + p.text());
        before = &p.within;
    }
    out.join(between)
}

/// Lists whose items are only there for the level, with the numbers that LibreOffice 24.2.7 gives them (its text files).
#[test]
fn inner_lists_go_on() {
    for (short, wanted) in [
        ("L( I( a l( I( b) I( c)))) x L+( I( l( I( d) I( e)))) x L+( I( f))", "1.a 1.b 2.c x 3.d 4.e x 2.f"),
        ("L( I( a l( I( b)))) x L+( I( l( I( c))) I( d)) x L+( I( e))", "1.a 1.b x 2.c 2.d x 3.e"),
        ("x L( I( l( I( a) I( b)))) x L+( I( c))", "x 1.a 2.b x 2.c"),
        ("x L( I( l( I( a))) I( b l( I( c)))) x", "x 1.a 2.b 1.c x"),
        ("L( I( a l( I( b))) I( l( I( c))) I( d))", "1.a 1.b 2.c 2.d"),
        ("L( I( a) I( l( I( b))) I( c))", "1.a 1.b 2.c"),
        ("L( I( a l( I( b) I( c))) I( d)) x L+( I( l( I( e))))", "1.a 1.b 2.c 2.d x 1.e"),
        ("L( I( a)) x L+( I(=5 l( I( b))) I( c))", "1.a x 1.b 2.c"),
        ("L( I( a)) x L+( I( l( I( b)) c) I( d))", "1.a x 1.b c 2.d"),
        ("L( I( a l( I( b l( I( c)))))) x L+( I( l( I( l( I( d))) I( e)))) x L+( I( f))", "1.a 1.b 1.c x 2.d 2.e x 2.f"),
        ("L( I( a l( I( b) I( c)))) x L( I( l( I( d)))) x L+( I( e))", "1.a 1.b 2.c x 1.d x 2.e"),
        ("L( I( a l( I( b)))) x L+( I( l( I( c)))) x L+( I( l( I( d))))", "1.a 1.b x 2.c x 3.d"),
        ("L( I( a)) x L+( I( l( I( b)) l( I( c)))) x", "1.a x 1.b 1.c x"),
        ("L( I( a l( I( b)))) x L+( I( l( I(=7 c) I( d)))) x L+( I( e))", "1.a 1.b x 7.c 8.d x 2.e"),
        ("L( I( a)) L+( I( l( I( b)))) L+( I( c))", "1.a 1.b 2.c"),
    ] {
        let file = listed(short);
        let document = opened(&file).unwrap();
        assert_eq!(counted(&document, " "), wanted, "{short}");
        assert_eq!(part(&odt::write(&document, None, NONE, NOWHERE).unwrap().bytes, "content.xml"), part(&file, "content.xml"), "{short}");
        // Each of them written anew, among those that are not, and all of them.
        for nth in 0..=document.paragraphs.len() {
            let mut other = document.clone();
            for (at, p) in other.paragraphs.iter_mut().enumerate() { if at == nth || nth == document.paragraphs.len() { p.rich.push("!", Look::default()); } }
            let written = odt::write(&other, None, NONE, NOWHERE).unwrap();
            assert!(written.lost.is_none(), "{short} {nth}");
            if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{}-{nth}.odt", wanted.replace(' ', "_")), &written.bytes).unwrap(); }
            assert_eq!(counted(&odt::read(&written.bytes).unwrap(), " ").replace('!', ""), wanted, "{short} {nth}\n{}", part(&written.bytes, "content.xml"));
        }
    }
}

/// What the lists within keep of the outer one has a bound; beyond it that is an item like any other.
#[test]
fn much_said_of_an_outer_list_is_not_kept_by_each_inner_one() {
    let file = listed("L( I( l( I( a)))) x");
    let content = part(&file, "content.xml");
    let (inner, long) = ("<text:list><text:list-item><text:p>a</text:p></text:list-item></text:list>", "z".repeat(100_000));
    assert_eq!((content.matches(inner).count(), content.matches("<text:list text:style-name=\"LX\">").count()), (1, 1));
    let content = content.replace(inner, &inner.repeat(10_000)).replace("<text:list text:style-name=\"LX\">", &format!("<text:list text:style-name=\"LX\" xml:id=\"{long}\">"));
    let document = opened(&with(&file, &[("content.xml", &content)])).unwrap();
    assert_eq!(document.paragraphs.len(), 10_001);
    assert!(document.containers.values().map(String::len).sum::<usize>() < 5 << 20);
}

fn the_same(one: &str, other: &str, seed: u64) {
    if one == other { return; }
    let at = one.bytes().zip(other.bytes()).position(|(a, b)| a != b).unwrap_or(one.len().min(other.len()));
    let near = |text: &str| -> String { String::from_utf8_lossy(&text.as_bytes()[at.saturating_sub(300)..text.len().min(at + 500)]).into() };
    panic!("seed {seed}\n{}\n---\n{}", near(one), near(other));
}

#[test]
fn any_document_is_written_and_read_again() {
    let mut bad = 0;
    // More: a page that begins in what is left of a table's first words, within another table; a list of contents whose title has a
    // note that paragraphs were taken out of.
    for seed in (1..=rounds(1200)).chain([51357, 54225, 1505, 1814]) {
        let document = any(seed);
        let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
        if written.lost.is_some() {
            bad += 1;
            if bad > 3 { continue; }
            let document = least(document, |document| odt::write(document, None, NONE, NOWHERE).unwrap().lost.is_some());
            let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
            let (wanted, nth) = (odt::fitted(&document).wanted(), written.lost.unwrap());
            let content = part(&written.bytes, "content.xml");
            println!("SEED {seed} paragraph {nth}\n{}\nWANT {}\nGOT  {}\n", &content[content.find("<office:text").unwrap()..content.find("</office:text").unwrap()], all(&wanted).join("\n     "), all(&odt::read(&written.bytes).unwrap()).join("\n     "));
            continue;
        }
        // What was read is left as it is, and boxes stand and look as they did.
        let again = opened(&written.bytes).unwrap();
        for (wanted, got) in boxed::standing(&document, &again) { assert_eq!(got, wanted, "seed {seed}"); }
        let more = odt::write(&again, None, NONE, NOWHERE).unwrap();
        assert!(more.lost.is_none() && more.left.is_empty(), "seed {seed} {:?}", more.left);
        assert_eq!(again.recording, document.recording, "seed {seed}");
        the_same(&part(&more.bytes, "content.xml"), &part(&written.bytes, "content.xml"), seed);
        the_same(&part(&more.bytes, "styles.xml"), &part(&written.bytes, "styles.xml"), seed);
        // The same without what the file has of it.
        let mut anew = again.clone();
        for paragraph in &mut anew.paragraphs { paragraph.origin = None; }
        let written = odt::write(&anew, None, NONE, NOWHERE).unwrap();
        assert!(written.lost.is_none(), "seed {seed}");
        // Some of its lists within others that are there for the level alone.
        for (nth, raw) in anew.containers.values_mut().filter(|raw| raw.contains("text:style-name=\"WL")).enumerate() { if (seed as usize + nth) % 3 > 0 { *raw = [raw.as_str(), "\0"].repeat((seed as usize + nth) % 3).concat() + raw; } }
        let written = odt::write(&anew, None, NONE, NOWHERE).unwrap();
        if let Some(nth) = written.lost {
            let content = part(&written.bytes, "content.xml");
            panic!("SEED {seed} paragraph {nth}\n{}\nWANT {}\nGOT  {}", &content[content.find("<office:text").unwrap()..content.find("</office:text").unwrap()], all(&odt::fitted(&anew).wanted()).join("\n     "), all(&odt::read(&written.bytes).unwrap()).join("\n     "));
        }
    }
    assert_eq!(bad, 0, "documents that lost something");
}

/// Whether a comment is on words before and after some that it is not on: there it goes from the first to the last of them.
fn holed(document: &Document) -> bool {
    let (mut open, mut done) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    document.paragraphs.iter().flat_map(|p| p.rich.spans().map(|(range, look)| (&p.rich.text[range], look.said))).filter(|(words, _)| words.contains(|c: char| c != OBJECT && !c.is_whitespace())).any(|(_, said)| {
        let now: std::collections::BTreeSet<Id> = document.said(said).iter().copied().collect();
        done.extend(open.difference(&now).copied());
        open = now;
        open.iter().any(|id| done.contains(id))
    })
}

/// Every comment comes back, on the words it was on.
#[test]
fn comments_of_dice_come_back() {
    let mut met = 0;
    for seed in 1..=rounds(1200) {
        let mut document = any(seed);
        // A comment stays in the text or in the note it begins in.
        comments::storied(&mut document, |_| false);
        let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
        let again = odt::read(&written.bytes).unwrap();
        // Notes without a sign are left out, a second sign becomes a number, and references may become words, and that is told.
        if written.left.iter().any(|(what, _)| what.contains("note") || what.starts_with("references")) { continue; }
        // The numbers of captions are digits in notes, heads and feet.
        series::without(&mut document);
        if holed(&document) { continue; }
        // Without the signs of things and spaces, of which not all have a place there.
        let [mut was, mut now] = [&document, &again].map(|document| talks(document).iter().map(|talk| talk.replace('\u{FFFC}', "").replace("\\n", " ").replace([' ', '/'], "")).collect::<Vec<_>>());
        met += was.len();
        was.sort();
        now.sort();
        assert_eq!(now, was, "seed {seed}\n{:?}\n{}\n{}", written.left, all(&document).join("\n"), all(&again).join("\n"));
    }
    assert!(met > 300 || rounds(1200) < 1200, "{met}");
}

/// Without what the numbers of captions and references to them say: they follow those before them, which may be gone.
fn uncounted(text: &str) -> String {
    let mut parts = text.split("<text:sequence");
    let first = parts.next().unwrap_or("").to_string();
    parts.fold(first, |all, part| match part.split_once("</text:sequence") { Some((tag, rest)) => all + tag.split('>').next().unwrap_or("") + rest, None => all + part })
}

/// What was changed is there, and the blocks nobody touched are the file's own; a section without its other end goes, of two signs of one note one, a program's text beside another says where it ends, and the second part of a list where it goes on.
fn kept(document: &Document) -> Result<Vec<u8>, String> {
    let fitted = odt::fitted(document);
    let written = odt::write(document, None, NONE, NOWHERE).map_err(String::from)?;
    // The heads and feet of pages stand in the other part, and what is read has the usual names for the spaces of names.
    let content = uncounted(&odt::read(&written.bytes)?.source.text.replace('\u{FDD0}', ""));
    if let Some(nth) = written.lost { let wanted = fitted.wanted(); let other = odt::read(&written.bytes)?; return Err(format!("paragraph {nth} of {}/{}\n  WANT {}\n  GOT  {}", wanted.paragraphs.len(), other.paragraphs.len(), said(&wanted, nth), said(&other, nth))); }
    let twice = fitted.left.iter().any(|(what, _)| what.starts_with("second signs"));
    // The kind of pages that the first paragraph asked for goes on with the one that is the first now.
    let first = document.paragraphs.iter().find(|p| !matches!(p.within.first(), Some(Frame::Note(_) | Frame::Box(_) | Frame::End(_)))).and_then(|p| p.origin).map(|from| from.block()).filter(|&block| block > 0 && document.source.text.contains("style:master-page-name="));
    for &block in fitted.intact.iter().filter(|&&block| !twice && Some(block) != first) { let bytes = &uncounted(&document.source.text[document.source.blocks[block].bytes.clone()].replace('\u{FDD0}', "")); if !content.contains(bytes.as_str()) && !bytes.contains("\"Preformatted_20_Text\"") && !bytes.starts_with("<text:section") && !bytes.starts_with("<text:list") && !bytes.starts_with("</") { return Err(format!("block {block} is another one: {bytes}")); } }
    Ok(written.bytes)
}

/// MIND_FILES: a list of files by other programs, which are changed here and there.
#[test]
#[ignore]
fn files_are_changed() {
    let (mut all, mut good) = (0, 0);
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let Ok(document) = opened(&std::fs::read(path).unwrap()) else { continue };
        for round in 0..rounds(3) {
            let mut other = document.clone();
            changed(&mut other, &mut Dice((nth as u64 * 1000 + round + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1));
            all += 1;
            match kept(&other) { Ok(bytes) => { good += 1; if let (0, Ok(to)) = (round, std::env::var("MIND_TO")) { std::fs::write(format!("{to}/{nth:04}_{}", path.rsplit('/').next().unwrap()), bytes).unwrap(); } } Err(why) => println!("{path} {round}: {}", why.chars().take(1500).collect::<String>()) }
        }
    }
    println!("{good} of {all} changed without a loss");
}

/// MIND_TO: a directory that documents of dice are written to, for other programs to read.
#[test]
#[ignore]
fn made() { for seed in 1..=rounds(200) { std::fs::write(format!("{}/{seed:05}.odt", std::env::var("MIND_TO").unwrap()), odt::write(&any(seed), None, NONE, NOWHERE).unwrap().bytes).unwrap(); } }

/// MIND_FILES: a list of files by other programs. Each is written as it was, and anew.
#[test]
#[ignore]
fn files_are_left_as_they_were_and_written_anew() {
    let (mut all, mut good, mut kinds) = (0, 0, std::collections::BTreeMap::<String, usize>::new());
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        all += 1;
        let bytes = std::fs::read(path).unwrap();
        let begun = std::time::Instant::now();
        let document = match opened(&bytes) { Ok(document) => document, Err(why) => { println!("{path}: {why}"); continue; } };
        if let Err(why) = wire::take(&wire::put(&files::read(&bytes))) { println!("{path}: does not come from its reader: {why}"); }
        for thing in &document.things { if let Thing::Kept(kept) = thing { let name = kept.file.split([' ', '>', '/']).next().unwrap_or(""); *kinds.entry(format!("{:?} {} {name}", kept.stands, kept.what)).or_default() += 1; } }
        let boxes = document.things.iter().filter(|thing| matches!(thing, Thing::Box(_))).count();
        if boxes > 0 { *kinds.entry("boxes, files with".into()).or_default() += 1; *kinds.entry("boxes, all".into()).or_default() += boxes; if std::env::var("MIND_ALL").is_ok() { println!("BOXES {boxes} {path}"); } }
        for (_, what) in &document.source.fragile { *kinds.entry(format!("fragile: {what}")).or_default() += 1; }
        let same = odt::write(&document, None, NONE, NOWHERE).unwrap();
        if ["content.xml", "styles.xml"].iter().any(|name| part(&same.bytes, name) != part(&bytes, name)) || same.lost.is_some() || !same.left.is_empty() { println!("{path}: not left as it was, lost {:?} left {:?}", same.lost, same.left); }
        let mut anew = document.clone();
        for paragraph in &mut anew.paragraphs { paragraph.origin = None; }
        let written = odt::write(&anew, None, NONE, NOWHERE).unwrap();
        let (was, now) = (talks(&document), talks(&odt::read(&written.bytes).unwrap()));
        if was != now { println!("{path}: its comments\n  WANT {was:?}\n  GOT  {now:?}"); }
        let took = begun.elapsed().as_millis();
        if took > 2000 { println!("{path}: {took} ms"); }
        match written.lost { None => good += 1, Some(nth) => { let (one, other) = (odt::fitted(&anew).wanted(), odt::read(&written.bytes).unwrap()); println!("{path}: paragraph {nth} of {}/{}\n  WANT {}\n  GOT  {}", one.paragraphs.len(), other.paragraphs.len(), said(&one, nth), said(&other, nth)); } }
        if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{all:04}_{}", path.rsplit('/').next().unwrap()), &written.bytes).unwrap(); }
    }
    for (kind, count) in kinds { println!("{count:6} {kind}"); }
    println!("{good} of {all} written anew without a loss");
}

/// MIND_LIST: lines of two files each, of which the second was made of the first by another program. What differs is printed.
#[test]
#[ignore]
fn against() {
    let read = |path: &str| { let bytes = std::fs::read(path).unwrap(); if path.ends_with(".odt") { opened(&bytes).unwrap() } else { blocks::read(core::str::from_utf8(&bytes).unwrap()).unwrap() } };
    let (mut all, mut good) = (0, 0);
    for line in std::fs::read_to_string(std::env::var("MIND_LIST").unwrap()).unwrap().lines() {
        let (a, b) = line.split_once('\t').unwrap();
        if !std::path::Path::new(b).exists() { println!("none: {b}"); continue; }
        // What LibreOffice has none of: links to nowhere, titles of pictures without words, and an end that is a table.
        let theirs = |mut document: Document| {
            let nowhere: Vec<Id> = (1..=document.things.len() as Id).filter(|&id| matches!(document.get(id), Some(Thing::Link { to, .. }) if to.is_empty())).collect();
            for thing in &mut document.things { if let Thing::Image { words, title, .. } = thing { if words.is_empty() { *words = core::mem::take(title); } } }
            for p in &mut document.paragraphs {
                let mut rich = Rich::default();
                for (range, mut look) in p.rich.spans() { if nowhere.contains(&look.link) { look.link = 0; } rich.push(&p.rich.text[range], look); }
                p.rich = rich;
            }
            loop {
                let body = document.paragraphs.iter().take_while(|p| !matches!(p.within.first(), Some(Frame::Note(_)))).count();
                if body < 2 || !document.paragraphs[body - 1].within.is_empty() || !document.paragraphs[body - 1].text().is_empty() { break; }
                document.paragraphs.remove(body - 1);
            }
            document
        };
        // Without the places other programs put in, and styles.
        let plain = |mut document: Document| { for thing in &mut document.things { if let Thing::Image { from: to, .. } | Thing::Link { to, .. } = thing { *to = to.trim_start_matches("../a/").trim_start_matches("../").replace("%5C%3C&amp%3B", "\\<&amp;"); } } document.source = Source::default(); for p in &mut document.paragraphs { p.origin = None; } theirs(odt::fitted(&document.loosened(false)).document.loosened(false)) };
        let (one, other) = (plain(odt::fitted(&read(a)).wanted()), plain(read(b)));
        // Nor has it items that begin with a list, or columns that no cell has for itself.
        let first = |at: usize| (0..one.paragraphs[at].within.len()).any(|depth| matches!(one.paragraphs[at].within[depth..], [Frame::Item(_), Frame::Item(_), ..]) && (at == 0 || shared(&one.paragraphs[at - 1].within, &one.paragraphs[at].within) <= depth));
        if (0..one.paragraphs.len()).any(first) || one.paragraphs.iter().any(|p| p.within.iter().any(|frame| matches!(frame, Frame::Cell(cell) if cell.across > 1))) { continue; }
        all += 1;
        match one.differs(&other) { None => good += 1, Some(nth) => println!("{b}\n  paragraph {nth} of {}/{}\n  WANT {}\n  GOT  {}", one.paragraphs.len(), other.paragraphs.len(), said(&one, nth), said(&other, nth)) }
    }
    println!("{good} of {all} the same");
}

/// The paragraphs of the files that MIND_FILES names, each with the number it shows, into the directory MIND_TO; written anew if MIND_ANEW is there.
#[test]
#[ignore]
fn numbers_are_shown() {
    let to = std::env::var("MIND_TO").unwrap();
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        let mut document = opened(&std::fs::read(path).unwrap()).unwrap();
        let name = path.rsplit('/').next().unwrap();
        if std::env::var("MIND_ANEW").is_ok() {
            for p in &mut document.paragraphs { p.origin = None; }
            let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
            println!("{name}: lost {:?}, left {:?}", written.lost, written.left);
            std::fs::write(format!("{to}/{name}"), &written.bytes).unwrap();
            document = opened(&written.bytes).unwrap();
        }
        let body = document.paragraphs.iter().filter(|p| !matches!(p.within.first(), Some(Frame::Note(_)))).cloned().collect();
        std::fs::write(format!("{to}/{name}.numbers"), counted(&Document { paragraphs: body, ..document }, "\n")).unwrap();
    }
}

#[test]
#[ignore]
fn shown() {
    let path = std::env::var("MIND_FILE").unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let document = if path.ends_with(".odt") { opened(&bytes).unwrap() } else { blocks::read(core::str::from_utf8(&bytes).unwrap()).unwrap() };
    for paragraph in &document.paragraphs { println!("{:?} {:?} align={:?} page={:?} face={:?} origin={:?}\n    {:?}", paragraph.kind, paragraph.within, paragraph.align, paragraph.page, document.get(paragraph.face), paragraph.origin.map(|o| (o.block(), o.nth())), paragraph.text()); for (range, look) in paragraph.rich.spans() { println!("        {range:?} {:x} {:?} {:?} {:?} {:?} {:?}", look.marks, look.colour, look.behind, document.get(look.link), document.get(look.object), document.get(look.face)); } }
    println!("beside {:?}\nfragile {:?}", document.source.beside, document.source.fragile);
    if let Ok(to) = std::env::var("MIND_TO") {
        let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
        println!("left {:?}\nlost {:?}", written.left, written.lost);
        std::fs::write(&to, &written.bytes).unwrap();
    }
    if let Ok(to) = std::env::var("MIND_MD") { let written = writing::write(&document); println!("lost {:?}", written.lost); std::fs::write(&to, written.text).unwrap(); }
}
