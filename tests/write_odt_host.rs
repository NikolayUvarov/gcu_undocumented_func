//! Host tests of `write`'s OpenDocument texts (write/src/odt, 258-APP-0341).
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/write_odt_host.rs -o <out> && <out>
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;

#[path = "../libmind/src/charset.rs"]
mod charset;
#[path = "../libmind/src/deflate.rs"]
mod deflate;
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
#[path = "../write/src/clip.rs"]
mod clip;
#[path = "../write/src/containers.rs"]
mod containers;
#[path = "../write/src/doc.rs"]
mod doc;
#[path = "../write/src/editing.rs"]
mod editing;
#[path = "../write/src/files.rs"]
mod files;
#[path = "../write/src/hypertext.rs"]
mod hypertext;
#[path = "../write/src/inline.rs"]
mod inline;
#[path = "../write/src/layers.rs"]
mod layers;
#[path = "../write/src/odt/mod.rs"]
mod odt;
#[path = "../write/src/packed.rs"]
mod packed;
#[path = "write_random.rs"]
mod random;
#[path = "../write/src/settled.rs"]
mod settled;
#[path = "../write/src/tables.rs"]
mod tables;
#[path = "../write/src/wire.rs"]
mod wire;
#[path = "../write/src/writing.rs"]
mod writing;

use doc::*;
use editing::{Editor, Place};
use random::*;

/// A file read as `write` opens it: with the file itself.
fn opened(bytes: &[u8]) -> Result<Document, &'static str> { let mut document = odt::read(bytes)?; document.source.package = bytes.to_vec(); Ok(document) }

/// The parts of a file, by their names.
fn part(bytes: &[u8], name: &str) -> String { String::from_utf8(package::Files::open(bytes, 1 << 26, "broken").unwrap().read(name).unwrap().unwrap()).unwrap() }

/// A document of dice, with what only such files have.
fn any(seed: u64) -> Document {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let own = seed % 4 != 0;
    let mut document = Document { own, ..Document::default() };
    let notes: Vec<Id> = (0..dice.roll(3)).map(|nth| document.thing(Thing::Note(format!("n{nth}")))).collect();
    grown(&mut dice, &mut document, &[], own, &notes, 0);
    for &note in &notes { grown(&mut dice, &mut document, &[Frame::Note(note)], own, &notes, 1); }
    if own { for paragraph in &mut document.paragraphs { match dice.roll(12) { 0 => paragraph.align = Align::Both, 1 => paragraph.page = true, _ => {} } } }
    document
}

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
    let empty = odt::write(&Document { paragraphs: vec![Paragraph::default()], ..Document::default() }, None).unwrap().bytes;
    let content = part(&empty, "content.xml");
    let at = content.find("<office:text>").unwrap() + 13;
    with(&empty, &[("content.xml", &[&content[..at], body, &content[content.find("</office:text>").unwrap()..]].concat())])
}
/// The paragraphs of a document in few words each.
fn all(document: &Document) -> Vec<String> { (0..document.paragraphs.len()).map(|nth| said(document, nth)).collect() }

/// Made by LibreOffice 24.2.7 of tests/data/write/libreoffice.fodt.
const SAMPLE: &str = "tests/data/write/libreoffice.odt";

#[test]
fn a_file_of_libreoffice_is_read() {
    let bytes = std::fs::read(SAMPLE).unwrap();
    let document = opened(&bytes).unwrap();
    let kept = |what: &str, words: &str| document.things.iter().any(|thing| matches!(thing, Thing::Kept(kept) if kept.what == what && kept.words == words));
    assert!(kept("place", "") && kept("change", "") && kept("comment", "A: Is it?") && kept("frame", "In a frame") && kept("section", "Columns") && kept("field", "1/2/26"));
    assert_eq!(document.source.beside, [("tracked changes".to_string(), 1), ("headers and footers of pages".into(), 1), ("paragraphs with fonts, sizes or margins of their own".into(), 1)]);
    assert!(document.source.fragile.is_empty());
    // What only such files have is left out, for the rest to be looked at.
    let plain = document.loosened(false);
    let lines: Vec<String> = all(&plain).into_iter().enumerate().filter(|(nth, _)| !matches!(nth, 1..=3)).map(|(_, line)| line).collect();
    assert_eq!(lines, [
        "Title Own page false [] \"A sample\"",
        "Body Own page false [] \"The first in two columns.\"",
        "Body Own page false [] \"The second in two columns.\"",
        "Body Own page false [item 2 of 1 from Some(1) loose true ticked None] \"one\"",
        "Body Own page false [item 2 of 1 from Some(1) loose true ticked None, item 4 of 3 from None loose true ticked None] \"within one\"",
        "Body Own page false [item 5 of 1 from Some(1) loose true ticked None] \"two\"",
        "Body Own page false [cell 0:0 of 6 1x2 head false Own] \"across two\"",
        "Body Own page false [cell 0:2 of 6 2x1 head false Own] \"down two\"",
        "Body Own page false [cell 1:0 of 6 1x1 head false Own] \"a\"",
        "Body Own page false [cell 1:1 of 6 1x1 head false Own] \"b\"",
        "Body Own page false [cell 1:1 of 6 1x1 head false Own] \"c\"",
        "Heading(1) Own page true [] \"The second part\"",
        "Body Own page false [quote 7] \"Said by somebody.\"",
        "Code Own page false [] \"fn main() {\\n    x;\\n}\"",
        "Body Own page false [] \"The end, on page 0.\"",
        "Body Own page false [note 9] \"What it says.\"",
    ].map(String::from));
    assert_eq!(said(&plain, 2), "Body Own page false [] \"Words, \" | \"bold ones\" 1 | \", \" | \"small red ones\" ink [192, 0, 0] | \" and \" | \"a link\" Link { to: \"https://example.org/a\", title: \"\" } | \", a note\" | \"\u{fffc}\" Note(\"1\") | \", words put in later and a field: 1/2/26.\"");
    assert!(said(&plain, 3).starts_with("Body Centre page false [] \"In the middle of the page"));
}

#[test]
fn what_nobody_changed_stays_as_it_is() {
    let bytes = std::fs::read(SAMPLE).unwrap();
    let mut document = opened(&bytes).unwrap();
    let same = odt::write(&document, Some(((2026, 12, 25), 3661))).unwrap();
    assert!(same.lost.is_none() && same.left.is_empty());
    for name in ["content.xml", "styles.xml", "settings.xml", "manifest.rdf"] { assert_eq!(part(&same.bytes, name), part(&bytes, name), "{name}"); }
    // The picture of the first page is of the old text.
    let files = package::Files::open(&same.bytes, 1 << 26, "broken").unwrap();
    assert!(!files.has("Thumbnails/thumbnail.png") && !part(&same.bytes, "META-INF/manifest.xml").contains("humbnail"));
    assert_eq!(files.archive.entries().next().map(|entry| (entry.name.to_string(), entry.method)), Some(("mimetype".into(), 0)));
    let meta = part(&same.bytes, "meta.xml");
    assert!(meta.contains("<dc:date>2026-12-25T01:01:01</dc:date>") && meta.contains("<meta:generator>MIND Core write</meta:generator>") && meta.contains("<dc:title>A sample</dc:title>") && !meta.contains("statistic"), "{meta}");
    // A word more in one paragraph: the other ones, the comment in it and its styles are the same.
    let old = document.source.text.clone();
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
        if let Err(why) = kept(&other) { for (nth, line) in all(&other.clone().loosened(false)).iter().enumerate() { println!("{nth:3} {line}"); } panic!("seed {seed}: {why}\n{}", part(&odt::write(&other, None).unwrap().bytes, "content.xml").split("<office:text").nth(1).unwrap()); }
    }
}

#[test]
fn a_document_of_ours_says_what_it_leaves_out() {
    let text = "---\ntitle: A\n---\n\n# Head\n\nA [link](#head) and [^1] twice[^1].\n\n```rust\nx\n```\n\n<div>\n\n> - a\n\n[^1]: Note\n\n    | a |\n    |---|\n    | b |\n";
    let document = blocks::read(text).unwrap();
    let written = odt::write(&document, None).unwrap();
    assert!(written.lost.is_none());
    let mut left: Vec<String> = written.left.into_iter().map(|(what, count)| format!("{count} {what}")).collect();
    left.sort();
    assert_eq!(left, ["1 blocks of HTML, which become a program's text", "1 quotes around more than plain paragraphs", "1 second signs of one note, which become its number", "1 tables in notes, which become their words", "1 the languages of programs' texts", "1 what the file says of itself at its beginning"]);
    let content = part(&written.bytes, "content.xml");
    assert!(content.contains("<text:bookmark text:name=\"head\"/>Head</text:h>") && content.contains("xlink:href=\"#head\""), "{content}");
    // A document with nothing in it.
    let empty = odt::write(&Document { paragraphs: vec![Paragraph::default()], ..Document::default() }, None).unwrap();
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
    assert_eq!(part(&odt::write(&lists, None).unwrap().bytes, "content.xml").matches("text:start-value=\"1\"").count(), 2);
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
        let bytes = match seed % 3 { 0 => sample.clone(), 1 => odt::write(&any(seed), None).unwrap().bytes, _ => writing::write(&any(seed)).text.into_bytes() };
        let mut answer = there(files::read(&bytes));
        for _ in 0..1 + dice.roll(4) {
            let at = dice.roll(answer.len());
            match dice.roll(5) { 0 => { answer.remove(at); } 1 => answer.insert(at, dice.roll(256) as u8), 2 => answer[at] = answer[at].wrapping_add(1), 3 => answer[at] = dice.roll(256) as u8, _ => { let to = (at + dice.roll(40)).min(answer.len()); answer.drain(at..to); } }
            if answer.is_empty() { break; }
        }
        let Ok((mut document, _)) = wire::take(&answer) else { continue };
        good += 1;
        if document.source.format == Format::Odt { document.source.package = bytes; }
        for format in [Format::Odt, Format::Markdown] { let _ = files::written(&document, format, None); }
        let mut editor = Editor::new(document);
        for _ in 0..20 {
            let paragraph = dice.roll(editor.document.paragraphs.len());
            editor.go(Place { paragraph, at: 0 }, false);
            let _ = match dice.roll(8) { 0 => editor.typed('a'), 1 => editor.enter(), 2 => editor.erase(false, false), 3 => editor.change_table(tables::Cells::Below), 4 => editor.quote(), 5 => editor.list(containers::List::Boxes), 6 => editor.indent(true), _ => editor.erase(true, false) };
        }
        while editor.undo(false) {}
        let _ = files::written(&editor.document, Format::Odt, None);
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
        let mut broken = |text: &str| {
            let mut text = text.to_string();
            for _ in 0..1 + dice.roll(3) {
                // Whole tags, mostly: other things end the reading at once.
                let tags: Vec<(usize, usize)> = text.match_indices('<').filter_map(|(at, _)| text[at..].find('>').map(|end| (at, at + end + 1))).collect();
                let ((a, b), (c, d)) = (tags[dice.roll(tags.len())], tags[dice.roll(tags.len())]);
                match dice.roll(6) {
                    0 => text.replace_range(a..b, ""),
                    1 => { let tag = text[c..d].to_string(); text.insert_str(a, &tag); }
                    2 => { let tag = text[c..d].to_string(); text.replace_range(a..b, &tag); }
                    3 if b <= c => { let more = text[a..d].to_string(); text.insert_str(d, &more); }
                    4 => { let tag = text[a..b].replace(|c: char| c.is_ascii_digit(), ["9999999999", "-1", "0", "x"][dice.roll(4)]); text.replace_range(a..b, &tag); }
                    _ => { let tag = text[a..b].replace("=\"", ["=\"&#0;", "='", " \"", "=\"&lt;"][dice.roll(4)]); text.replace_range(a..b, &tag); }
                }
                if text.len() > 200_000 { break; }
            }
            text
        };
        let bytes = if seed % 3 == 0 { with(&sample, &[("styles.xml", &broken(&styles))]) } else { with(&sample, &[("content.xml", &broken(&content))]) };
        let Ok(document) = opened(&bytes) else { continue };
        good += 1;
        let mut anew = document.clone();
        for paragraph in &mut anew.paragraphs { paragraph.origin = None; }
        for document in [document, anew] { let _ = odt::write(&document, None); }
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
    let written = odt::write(&document, None).unwrap();
    timed("written", begun);
    println!("{} paragraphs, {} bytes, content {} bytes, lost {:?}", document.paragraphs.len(), written.bytes.len(), part(&written.bytes, "content.xml").len(), written.lost);
    let begun = std::time::Instant::now();
    let mut again = opened(&written.bytes).unwrap();
    timed("read", begun);
    let begun = std::time::Instant::now();
    assert!(odt::write(&again, None).unwrap().lost.is_none());
    timed("left as it is", begun);
    let nth = again.paragraphs.len() / 2;
    again.paragraphs[nth].rich.push("x", Look::default());
    again.paragraphs[nth].origin = None;
    let begun = std::time::Instant::now();
    assert!(odt::write(&again, None).unwrap().lost.is_none());
    timed("one word more", begun);
}

/// The fewest paragraphs that still lose something say more.
fn least(mut document: Document, bad: impl Fn(&Document) -> bool) -> Document {
    let mut nth = 0;
    while nth < document.paragraphs.len() {
        let mut less = document.clone();
        less.paragraphs.remove(nth);
        less.paragraphs = tables::filled(less.paragraphs, 0);
        if less.paragraphs.len() < document.paragraphs.len() && !less.paragraphs.is_empty() && bad(&less) { document = less; } else { nth += 1; }
    }
    document
}

#[test]
fn any_document_is_written_and_read_again() {
    let mut bad = 0;
    for seed in 1..=rounds(1200) {
        let document = any(seed);
        let written = odt::write(&document, None).unwrap();
        if written.lost.is_some() {
            bad += 1;
            if bad > 3 { continue; }
            let document = least(document, |document| odt::write(document, None).unwrap().lost.is_some());
            let written = odt::write(&document, None).unwrap();
            let (wanted, nth) = (odt::fitted(&document).document, written.lost.unwrap());
            let content = part(&written.bytes, "content.xml");
            println!("SEED {seed} paragraph {nth}\n{}\nWANT {:?}\nGOT  {:?}\n", &content[content.find("<office:text").unwrap()..], wanted.paragraphs.get(nth), odt::read(&written.bytes).unwrap().paragraphs.get(nth));
            continue;
        }
        // What was read is left as it is.
        let again = opened(&written.bytes).unwrap();
        let more = odt::write(&again, None).unwrap();
        assert!(more.lost.is_none() && more.left.is_empty(), "seed {seed} {:?}", more.left);
        assert_eq!(part(&more.bytes, "content.xml"), part(&written.bytes, "content.xml"), "seed {seed}");
        assert_eq!(part(&more.bytes, "styles.xml"), part(&written.bytes, "styles.xml"), "seed {seed}");
        // The same without what the file has of it.
        let mut anew = again.clone();
        for paragraph in &mut anew.paragraphs { paragraph.origin = None; }
        let anew = odt::write(&anew, None).unwrap();
        assert!(anew.lost.is_none(), "seed {seed}");
    }
    assert_eq!(bad, 0, "documents that lost something");
}

/// Changes of dice in a document: words added, paragraphs taken away, put twice or elsewhere.
fn changed(document: &mut Document, dice: &mut Dice) {
    for _ in 0..1 + dice.roll(4) {
        let at = dice.roll(document.paragraphs.len());
        let fixed = document.alone(&document.paragraphs[at]).is_some();
        match dice.roll(6) {
            0..=2 if !fixed => { let p = &mut document.paragraphs[at]; if p.kind != Kind::Rule { let look = p.rich.runs.last().map_or(Look::default(), |run| Look { object: 0, ..run.look }); p.rich.push(" new", look); p.origin = None; } }
            3 if document.paragraphs.len() > 1 => { document.paragraphs.remove(at); }
            4 => { let mut copy = document.paragraphs[at].clone(); copy.origin = None; document.paragraphs.insert(at + 1, copy); }
            5 => { let to = dice.roll(document.paragraphs.len()); document.paragraphs.swap(at, to); }
            _ => {}
        }
    }
    // As the editor keeps it.
    let (mut paragraphs, mut last) = (core::mem::take(&mut document.paragraphs), document.last);
    containers::mended(&mut paragraphs, &mut last, &mut document.containers);
    (document.paragraphs, document.last) = (tables::filled(paragraphs, 0), last);
}

/// What was changed is there, and the blocks nobody touched are the file's own; a section without its other end goes, of two signs of one note one, a program's text beside another says where it ends, and the second part of a list where it goes on.
fn kept(document: &Document) -> Result<Vec<u8>, String> {
    let fitted = odt::fitted(document);
    let written = odt::write(document, None).map_err(String::from)?;
    let content = part(&written.bytes, "content.xml");
    if let Some(nth) = written.lost { let other = odt::read(&written.bytes)?; return Err(format!("paragraph {nth} of {}/{}\n  WANT {}\n  GOT  {}", fitted.document.paragraphs.len(), other.paragraphs.len(), said(&fitted.document, nth), said(&other, nth))); }
    let twice = fitted.left.iter().any(|(what, _)| what.starts_with("second signs"));
    for &block in fitted.intact.iter().filter(|_| !twice) { let bytes = &document.source.text[document.source.blocks[block].bytes.clone()]; if !content.contains(bytes) && !bytes.contains("\"Preformatted_20_Text\"") && !bytes.starts_with("<text:section") && !bytes.starts_with("<text:list") && !bytes.starts_with("</") { return Err(format!("block {block} is another one: {bytes}")); } }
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
fn made() { for seed in 1..=rounds(200) { std::fs::write(format!("{}/{seed:05}.odt", std::env::var("MIND_TO").unwrap()), odt::write(&any(seed), None).unwrap().bytes).unwrap(); } }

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
        for (_, what) in &document.source.fragile { *kinds.entry(format!("fragile: {what}")).or_default() += 1; }
        let same = odt::write(&document, None).unwrap();
        if part(&same.bytes, "content.xml") != document.source.text || same.lost.is_some() || !same.left.is_empty() { println!("{path}: not left as it was, lost {:?} left {:?}", same.lost, same.left); }
        let mut anew = document.clone();
        for paragraph in &mut anew.paragraphs { paragraph.origin = None; }
        let written = odt::write(&anew, None).unwrap();
        let took = begun.elapsed().as_millis();
        if took > 2000 { println!("{path}: {took} ms"); }
        match written.lost { None => good += 1, Some(nth) => { let (one, other) = (odt::fitted(&anew).document, odt::read(&written.bytes).unwrap()); println!("{path}: paragraph {nth} of {}/{}\n  WANT {}\n  GOT  {}", one.paragraphs.len(), other.paragraphs.len(), said(&one, nth), said(&other, nth)); } }
        if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{all:04}_{}", path.rsplit('/').next().unwrap()), &written.bytes).unwrap(); }
    }
    for (kind, count) in kinds { println!("{count:6} {kind}"); }
    println!("{good} of {all} written anew without a loss");
}

/// A paragraph in a few words.
fn said(document: &Document, nth: usize) -> String {
    let Some(p) = document.paragraphs.get(nth) else { return "nothing".into() };
    let within: Vec<String> = p.within.iter().map(|frame| match frame { Frame::Quote(id) => format!("quote {id}"), Frame::Note(id) => format!("note {id}"), Frame::Item(i) => format!("item {} of {} from {:?} loose {} ticked {:?}", i.item, i.list, i.from, i.loose, i.ticked), Frame::Cell(c) => format!("cell {}:{} of {} {}x{} head {} {:?}", c.row, c.column, c.table, c.down, c.across, c.head, c.align) }).collect();
    let words: Vec<String> = p.rich.spans().map(|(range, look)| format!("{:?}{}{}{}{}{}", &p.rich.text[range], if look.marks > 0 { format!(" {:x}", look.marks) } else { String::new() }, look.colour.map_or(String::new(), |c| format!(" ink {c:?}")), look.behind.map_or(String::new(), |c| format!(" on {c:?}")), document.get(look.link).map_or(String::new(), |t| format!(" {t:?}")), document.get(look.object).map_or(String::new(), |t| format!(" {t:?}")))).collect();
    format!("{:?} {:?} page {} [{}] {}", p.kind, p.align, p.page, within.join(", "), words.join(" | "))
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
        let (one, other) = (plain(odt::fitted(&read(a)).document), plain(read(b)));
        // Nor has it items that begin with a list, or columns that no cell has for itself.
        let first = |at: usize| (0..one.paragraphs[at].within.len()).any(|depth| matches!(one.paragraphs[at].within[depth..], [Frame::Item(_), Frame::Item(_), ..]) && (at == 0 || shared(&one.paragraphs[at - 1].within, &one.paragraphs[at].within) <= depth));
        if (0..one.paragraphs.len()).any(first) || one.paragraphs.iter().any(|p| p.within.iter().any(|frame| matches!(frame, Frame::Cell(cell) if cell.across > 1))) { continue; }
        all += 1;
        match one.differs(&other) { None => good += 1, Some(nth) => println!("{b}\n  paragraph {nth} of {}/{}\n  WANT {}\n  GOT  {}", one.paragraphs.len(), other.paragraphs.len(), said(&one, nth), said(&other, nth)) }
    }
    println!("{good} of {all} the same");
}

#[test]
#[ignore]
fn shown() {
    let path = std::env::var("MIND_FILE").unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let document = if path.ends_with(".odt") { opened(&bytes).unwrap() } else { blocks::read(core::str::from_utf8(&bytes).unwrap()).unwrap() };
    for paragraph in &document.paragraphs { println!("{:?} {:?} align={:?} page={} face={:?} origin={:?}\n    {:?}", paragraph.kind, paragraph.within, paragraph.align, paragraph.page, document.get(paragraph.face), paragraph.origin.map(|o| (o.block, o.nth)), paragraph.text()); for (range, look) in paragraph.rich.spans() { println!("        {range:?} {:x} {:?} {:?} {:?} {:?} {:?}", look.marks, look.colour, look.behind, document.get(look.link), document.get(look.object), document.get(look.face)); } }
    println!("beside {:?}\nfragile {:?}", document.source.beside, document.source.fragile);
    if let Ok(to) = std::env::var("MIND_TO") {
        let written = odt::write(&document, None).unwrap();
        println!("left {:?}\nlost {:?}", written.left, written.lost);
        std::fs::write(&to, &written.bytes).unwrap();
    }
    if let Ok(to) = std::env::var("MIND_MD") { let written = writing::write(&document); println!("lost {:?}", written.lost); std::fs::write(&to, written.text).unwrap(); }
}
