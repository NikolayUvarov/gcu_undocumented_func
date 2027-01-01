//! Host tests of `write`'s Office Open XML texts (write/src/docx, 258-APP-0342).
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/write_docx_host.rs -o <out> && <out>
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
#[path = "write_docx_ends.rs"]
mod ended;
#[path = "write_docx_contents.rs"]
mod contents_there;
#[path = "write_docx_headings.rs"]
mod counted;
#[path = "write_docx_walls.rs"]
mod walled;
#[path = "write_docx_boxes.rs"]
mod boxed;
#[path = "write_docx_figures.rs"]
mod figured;
#[path = "write_docx_charts.rs"]
mod charted;
#[path = "write_docx_sheets.rs"]
mod sheeted;
#[path = "write_docx_close.rs"]
mod close_there;
#[path = "write_docx_capitals.rs"]
mod capitals;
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

use boxes::Boxed;
use editing::{Editor, Place};
use doc::*;
use random::*;

/// A file read as `write` opens it: with the file itself.
// Whatever is read comes through to the screen from the process that read it.
fn opened(bytes: &[u8]) -> Result<Document, &'static str> {
    let mut document = docx::read(bytes)?;
    if let Err(why) = wire::take(&wire::put(&Ok((document.clone(), None)))) { panic!("{why}"); }
    document.source.package = bytes.to_vec();
    Ok(document)
}

/// The parts of a file, by their names.
fn part(bytes: &[u8], name: &str) -> String { String::from_utf8(package::Files::open(bytes, 1 << 26, "broken").unwrap().read(name).unwrap().unwrap()).unwrap() }

/// No picture is there to be measured.
const NONE: &dyn Fn(&str, usize) -> Option<Vec<u8>> = &|_, _| None;
/// No pages are known.
const NOWHERE: &dyn Fn(&Document) -> Vec<Option<ends::Folio>> = &|_| Vec::new();
fn made(document: &Document) -> office::Written { docx::write(document, None, NONE, NOWHERE).unwrap() }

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
    let empty = made(&Document { paragraphs: vec![Paragraph::default()], ..Document::default() }).bytes;
    let document = part(&empty, "word/document.xml");
    with(&empty, &[("word/document.xml", &[&document[..document.find("<w:body>").unwrap() + 8], body, &document[document.rfind("<w:sectPr").unwrap()..]].concat())])
}
/// The paragraphs of a text, without what only such files have.
fn plain(body: &str) -> Vec<String> { all(&opened(&holding(body)).unwrap().loosened(false)) }

/// Made by LibreOffice 24.2.7 of tests/data/write/libreoffice.fodt.
const SAMPLE: &str = "tests/data/write/libreoffice.docx";

#[test]
fn a_file_of_libreoffice_is_read() {
    let document = opened(&std::fs::read(SAMPLE).unwrap()).unwrap();
    let kept = |what: &str, words: &str| document.things.iter().any(|thing| matches!(thing, Thing::Kept(kept) if kept.what == what && kept.words == words));
    assert!(kept("place", "") && kept("frame", "In a frame") && kept("section", "") && kept("field", "1/2/26"));
    assert_eq!(document.source.beside, []);
    assert!(document.source.fragile.is_empty());
    assert_eq!(talks(&document), ["\"\u{fffc}\" [A 2026-01-02T03:04:05 \"Is it?\"]"]);
    let plain = bare(document.loosened(false));
    let lines: Vec<String> = all(&plain).into_iter().enumerate().filter(|(nth, _)| *nth != 2).map(|(_, line)| line).collect();
    assert_eq!(lines, [
        "Title Centre above=12pt below=6pt page false [] \"A sample\"",
        "Heading(1) Left left=0mm first=0mm page false [] \"The first part\"",
        "Body Centre left=12.7mm page false [] \"In the middle of the page, and a frame.\"",
        "Body Left above=0pt below=7pt line=115% page false [] \"The first in two columns.\"",
        "Body Left above=0pt below=7pt line=115% page false [] \"The second in two columns.\"",
        "Body Left page false [item 1 of 2 from Some(1) loose true ticked None .list sign=\"%n)\"] \"one\"",
        "Body Left page false [item 1 of 2 from Some(1) loose true ticked None .list sign=\"%n)\", item 3 of 4 from None loose true ticked None .list sign=\"–\"] \"within one\"",
        "Body Left page false [item 5 of 2 from Some(1) loose true ticked None .list sign=\"%n)\"] \"two\"",
        "Body Own line=100% page false [cell 0:0 of 6 1x2 head false Left columns=42.3,28.2,56.4mm indent=-0.1mm lines=0.5pt,#000000 background=#eeeeee room=1.3,1.3,1.3,1.3mm] \"across two\"",
        "Body Own line=100% page false [cell 0:2 of 6 2x1 head false Left columns=42.3,28.2,56.4mm indent=-0.1mm lines=0.5pt,#000000 background=#eeeeee room=1.3,1.3,1.3,1.3mm] \"down two\"",
        "Body Own line=100% page false [cell 1:0 of 6 1x1 head false Left columns=42.3,28.2,56.4mm indent=-0.1mm lines=0.5pt,#000000 background=#eeeeee room=1.3,1.3,1.3,1.3mm] \"a\"",
        "Body Own line=100% page false [cell 1:1 of 6 1x1 head false Left columns=42.3,28.2,56.4mm indent=-0.1mm lines=0.5pt,#000000 background=#eeeeee room=1.3,1.3,1.3,1.3mm] \"b\"",
        "Body Own line=100% page false [cell 1:1 of 6 1x1 head false Left columns=42.3,28.2,56.4mm indent=-0.1mm lines=0.5pt,#000000 background=#eeeeee room=1.3,1.3,1.3,1.3mm] \"c\"",
        "Heading(1) Left left=0mm first=0mm page true [] \"The second part\"",
        "Body Left above=0pt below=14.15pt left=5.1mm right=10mm first=0mm page false [quote 7] \"Said by somebody.\"",
        "Code Own page false [] \"fn main() {\\n    x;\\n}\"",
        "Body Left above=0pt below=7pt line=115% page false [] \"The end, on page \" | \"\u{fffc}\" Count(Page) | \".\"",
        "Body Left page false [note 10] \"What it says.\"",
        "Body Left line=100% tabs=85mm:center,170mm:right page false [page-head] \"The head of the page\"",
    ].map(String::from));
    assert_eq!(said(&plain, 2), "Body Left above=0pt below=7pt line=115% page false [] \"Words, \" | \"bold ones\" 1 | \", \" | \"small red ones\" ink [192, 0, 0] | \" and \" | \"a link\" Link { to: \"https://example.org/a\", title: \"\" } | \", a note\" | \"\u{fffc}\" Note(\"1\") | \", \" | \"words put in later\" +A | \" and a field: 1/2/26.\"");
}

#[test]
fn what_nobody_changed_stays_as_it_is() {
    let bytes = std::fs::read(SAMPLE).unwrap();
    let mut document = opened(&bytes).unwrap();
    let same = docx::write(&document, Some(((2026, 12, 25), 3661)), NONE, NOWHERE).unwrap();
    assert!(same.lost.is_none() && same.left.is_empty());
    let names: Vec<String> = package::Files::open(&bytes, 1 << 26, "broken").unwrap().archive.entries().map(|entry| entry.name.into()).collect();
    for name in names.iter().filter(|name| !name.starts_with("docProps/")) { assert_eq!(part(&same.bytes, name), part(&bytes, name), "{name}"); }
    let core = part(&same.bytes, "docProps/core.xml");
    assert!(core.contains(">2026-12-25T01:01:01Z</dcterms:modified>") && core.contains("<dc:title>A sample</dc:title>"), "{core}");
    assert!(part(&same.bytes, "docProps/app.xml").contains("MIND Core write"));
    // A word more in one paragraph: the other ones, and in it the comment and the frame, are the same.
    let words = |text: &str| text[text.find("<w:body>").unwrap()..text.find("</w:document>").unwrap()].to_string();
    let old = words(&document.source.text);
    let p = &mut document.paragraphs[3];
    p.rich.push(" More.", Look::default());
    p.origin = None;
    let written = kept(&document).unwrap();
    for name in names.iter().filter(|name| !name.starts_with("docProps/") && *name != "word/document.xml") { assert_eq!(part(&written, name), part(&bytes, name), "{name}"); }
    let new = words(&part(&written, "word/document.xml"));
    let (from, to) = (old[..old.find("In the middle").unwrap()].rfind("<w:p>").unwrap(), old.find("<w:p><w:pPr><w:sectPr>").unwrap());
    assert!(new.starts_with(&old[..from]), "{new}");
    assert!(new.ends_with(&old[to..]), "{new}");
    let changed = &new[from..new.len() - (old.len() - to)];
    assert!(changed.contains("<w:commentReference w:id=\"0\"/>") && changed.contains("<w:t>In a frame</w:t>") && changed.contains("<w:ind w:start=\"720\"/>") && changed.contains(" More.</w:t>"), "{changed}");
}

#[test]
fn what_changes_is_written_with_what_the_file_has() {
    let document = opened(&std::fs::read(SAMPLE).unwrap()).unwrap();
    for seed in 1..=rounds(400) {
        let mut other = document.clone();
        changed(&mut other, &mut Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1));
        if let Err(why) = kept(&other) { panic!("seed {seed}: {why}\n{}", part(&made(&other).bytes, "word/document.xml")); }
    }
}

/// A file with a comment that has an answer, and one that nothing in the text leads to.
fn discussed() -> Vec<u8> {
    let space = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" mc:Ignorable=\"w14\"";
    let bytes = holding("<w:p><w:r><w:t xml:space=\"preserve\">One </w:t></w:r><w:commentRangeStart w:id=\"3\"/><w:commentRangeStart w:id=\"4\"/><w:commentRangeStart w:id=\"77\"/><w:r><w:t>two</w:t></w:r><w:commentRangeEnd w:id=\"3\"/><w:r><w:commentReference w:id=\"3\"/></w:r><w:commentRangeEnd w:id=\"4\"/><w:r><w:rPr><w:i/></w:rPr><w:commentReference w:id=\"4\"/></w:r><w:r><w:t xml:space=\"preserve\"> three</w:t></w:r></w:p><w:p><w:r><w:t>Four</w:t></w:r></w:p>");
    let (types, relations) = (part(&bytes, "[Content_Types].xml"), part(&bytes, "word/_rels/document.xml.rels"));
    let kinds = [("comments", "comments", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments"), ("commentsExtended", "commentsExtended", "http://schemas.microsoft.com/office/2011/relationships/commentsExtended"), ("commentsIds", "commentsIds", "http://schemas.microsoft.com/office/2016/09/relationships/commentsIds")];
    let types = types.replace("</Types>", &(kinds.map(|(name, kind, _)| format!("<Override PartName=\"/word/{name}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml\"/>")).concat() + "</Types>"));
    let relations = relations.replace("</Relationships>", &(kinds.map(|(name, _, of)| format!("<Relationship Id=\"rId{name}\" Type=\"{of}\" Target=\"{name}.xml\"/>")).concat() + "</Relationships>"));
    with(&bytes, &[
        ("[Content_Types].xml", &types), ("word/_rels/document.xml.rels", &relations),
        ("word/comments.xml", &format!("<w:comments {space}>{ANN}{BOB}{CARL}</w:comments>")),
        ("word/commentsExtended.xml", "<w15:commentsEx xmlns:w15=\"http://schemas.microsoft.com/office/word/2012/wordml\"><w15:commentEx w15:paraId=\"0000000A\" w15:done=\"0\"/><w15:commentEx w15:paraId=\"0000000B\" w15:paraIdParent=\"0000000A\" w15:done=\"0\"/><w15:commentEx w15:paraId=\"0000000C\" w15:done=\"0\"/></w15:commentsEx>"),
        ("word/commentsIds.xml", "<w16cid:commentsIds xmlns:w16cid=\"http://schemas.microsoft.com/office/word/2016/wordml/cid\"><w16cid:commentId w16cid:paraId=\"0000000A\" w16cid:durableId=\"1000000A\"/><w16cid:commentId w16cid:paraId=\"0000000B\" w16cid:durableId=\"1000000B\"/><w16cid:commentId w16cid:paraId=\"0000000C\" w16cid:durableId=\"1000000C\"/></w16cid:commentsIds>"),
    ])
}
const ANN: &str = "<w:comment w:id=\"3\" w:author=\"Ann\" w:date=\"2026-01-02T03:04:05Z\" w:initials=\"A\"><w:p><w:r><w:annotationRef/></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>Is it?</w:t></w:r></w:p><w:p w14:paraId=\"0000000A\"><w:r><w:t>Really &amp; so</w:t></w:r></w:p></w:comment>";
const BOB: &str = "<w:comment w:id=\"4\" w:author=\"Bob\" w:date=\"2026-01-03T03:04:05Z\" w:initials=\"B\"><w:p w14:paraId=\"0000000B\"><w:r><w:t>Yes</w:t></w:r></w:p></w:comment>";
const CARL: &str = "<w:comment w:id=\"9\" w:author=\"Carl\" w:initials=\"C\"><w:p w14:paraId=\"0000000C\"><w:r><w:t>Nowhere</w:t></w:r></w:p></w:comment>";

#[test]
fn what_is_said_of_a_file_changes_only_there() {
    let bytes = discussed();
    let document = opened(&bytes).unwrap();
    assert_eq!(talks(&document), ["\"two\" [Ann 2026-01-02T03:04:05 \"Is it?\\nReally & so\"][Bob 2026-01-03T03:04:05 \"Yes\"]"]);
    let parts = ["word/document.xml", "word/styles.xml", "word/comments.xml", "word/commentsExtended.xml", "word/commentsIds.xml", "word/_rels/document.xml.rels", "[Content_Types].xml"];
    let changes = |document: Document| -> (Vec<u8>, Vec<&str>) { let now = kept(&document).unwrap(); let other = parts.into_iter().filter(|name| part(&now, name) != part(&bytes, name)).collect(); (now, other) };
    assert_eq!(changes(document.clone()).1, [""; 0]);
    let (id, eve) = (*document.comments.keys().next().unwrap(), Remark::new("Eve", "2026-12-26T10:00:00", "No\nnever"));
    let done = |change: &dyn Fn(&mut Editor)| { let mut editor = Editor::new(document.clone()); change(&mut editor); changes(editor.document) };
    // Settled: that is said of the first of them.
    let (now, other) = done(&|editor| editor.settle(id, true).unwrap());
    assert_eq!(other, ["word/commentsExtended.xml"]);
    assert_eq!(part(&now, "word/commentsExtended.xml"), part(&bytes, "word/commentsExtended.xml").replacen("done=\"0\"", "done=\"1\"", 1).replace("0000000A\" w15:done=\"0\"", "0000000A\" w15:done=\"1\""));
    assert!(docx::read(&now).unwrap().comments.values().all(|comment| comment.done));
    // Answered: the others are the file's own.
    let (now, other) = done(&|editor| editor.answer(id, eve.clone()).unwrap());
    assert_eq!(other, ["word/document.xml", "word/comments.xml", "word/commentsExtended.xml"]);
    let text = part(&now, "word/comments.xml");
    assert!(text.contains(&[ANN, BOB, CARL, "<w:comment w:id=\"10\" w:author=\"Eve\" w:date=\"2026-12-26T10:00:00Z\" w:initials=\"E\"><w:p>"].concat()), "{text}");
    assert!(part(&now, "word/document.xml").contains("<w:commentReference w:id=\"4\"/></w:r><w:commentRangeEnd w:id=\"10\"/><w:r><w:rPr><w:rStyle w:val=\"CommentReference\"/></w:rPr><w:commentReference w:id=\"10\"/></w:r><w:r><w:t xml:space=\"preserve\"> three"), "{}", part(&now, "word/document.xml"));
    assert_eq!(talks(&docx::read(&now).unwrap()), ["\"two\" [Ann 2026-01-02T03:04:05 \"Is it?\\nReally & so\"][Bob 2026-01-03T03:04:05 \"Yes\"][Eve 2026-12-26T10:00:00 \"No\\nnever\"]"]);
    // Other words: the same comment, by its names.
    let (now, other) = done(&|editor| editor.reword(id, 1, "Yes!", "2026-12-26T10:00:00").unwrap());
    assert_eq!(other, ["word/comments.xml"]);
    let text = part(&now, "word/comments.xml");
    assert!(text.contains(ANN) && text.contains(CARL) && text.contains("<w:comment w:id=\"4\" w:author=\"Bob\" w:date=\"2026-12-26T10:00:00Z\" w:initials=\"B\"><w:p w14:paraId=\"0000000B\">"), "{text}");
    // Taken out: the one nothing leads to stays.
    let (now, other) = done(&|editor| assert_eq!(editor.uncomment(Some(id)), 1));
    assert_eq!(other, ["word/document.xml", "word/comments.xml", "word/commentsExtended.xml", "word/commentsIds.xml"]);
    let (text, names) = (part(&now, "word/comments.xml"), part(&now, "word/commentsIds.xml") + &part(&now, "word/commentsExtended.xml"));
    assert!(!text.contains("Ann") && !text.contains("Bob") && text.contains(CARL) && !names.contains("0000000A") && !names.contains("0000000B") && names.contains("0000000C"), "{text} {names}");
    let text = part(&now, "word/document.xml");
    assert!(!text.contains("\"3\"/>") && !text.contains("\"4\"/>") && text.contains("<w:p><w:r><w:t>Four</w:t></w:r></w:p>"), "{text}");
    // A word more beside them, and a new one where the file has none.
    let (now, other) = done(&|editor| { editor.go(Place { paragraph: 1, at: 2 }, false); editor.typed('x').unwrap(); });
    assert_eq!(other, ["word/document.xml"]);
    assert_eq!(talks(&docx::read(&now).unwrap()), talks(&document));
    let mut editor = Editor::new(opened(&holding("<w:p><w:r><w:t>Four</w:t></w:r></w:p>")).unwrap());
    editor.comment(eve.clone()).unwrap();
    let now = kept(&editor.document).unwrap();
    assert_eq!(talks(&docx::read(&now).unwrap()), ["\"Four\" [Eve 2026-12-26T10:00:00 \"No\\nnever\"]"]);
    assert!(part(&now, "word/_rels/document.xml.rels").contains("Target=\"/word/comments.xml\"") && part(&now, "[Content_Types].xml").contains("/word/comments.xml") && !package::Files::open(&now, 1 << 26, "broken").unwrap().has("word/commentsExtended.xml"));
}

/// Marks between the blocks of a text belong to the paragraphs beside them.
#[test]
fn comments_stand_over_blocks() {
    // The answer has no marks of its own there.
    let bytes = discussed();
    let ends = "<w:commentRangeEnd w:id=\"3\"/><w:r><w:commentReference w:id=\"3\"/></w:r>";
    let body = |text: &str| { let old = part(&bytes, "word/document.xml"); with(&bytes, &[("word/document.xml", &[&old[..old.find("<w:body>").unwrap() + 8], text, &old[old.rfind("<w:sectPr").unwrap()..]].concat())]) };
    let one = |text: &str| { let document = opened(&body(text)).unwrap(); let same = made(&document); assert!(same.lost.is_none()); assert_eq!(part(&same.bytes, "word/document.xml"), document.source.text); let mut anew = document.clone(); for p in &mut anew.paragraphs { p.origin = None; } let anew = made(&anew); assert!(anew.lost.is_none()); assert_eq!(talks(&docx::read(&anew.bytes).unwrap()), talks(&document)); talks(&document) };
    let p = |text: &str| format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");
    let said = "[Ann 2026-01-02T03:04:05 \"Is it?\\nReally & so\"][Bob 2026-01-03T03:04:05 \"Yes\"]";
    assert_eq!(one(&[&p("a"), "<w:commentRangeStart w:id=\"3\"/>", &p("b"), &p("c"), "<w:commentRangeEnd w:id=\"3\"/><w:p><w:r><w:commentReference w:id=\"3\"/></w:r><w:r><w:t>d</w:t></w:r></w:p>"].concat()), [format!("\"b/c\" {said}")]);
    assert_eq!(one(&["<w:p><w:r><w:t>a</w:t></w:r><w:commentRangeStart w:id=\"3\"/></w:p>", &p("b"), &format!("<w:p><w:r><w:t>c</w:t></w:r>{ends}</w:p>")].concat()), [format!("\"b/c\" {said}")]);
    // Over the cells of a table, in a link, and one that is only a place.
    assert_eq!(one(&["<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"1\"/><w:gridCol w:w=\"1\"/></w:tblGrid><w:tr><w:tc><w:p><w:commentRangeStart w:id=\"3\"/><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r>", ends, "</w:p></w:tc></w:tr></w:tbl>", &p("c")].concat()), [format!("\"a/b\" {said}")]);
    assert_eq!(one(&format!("<w:p><w:hyperlink w:anchor=\"x\"><w:r><w:t>a</w:t></w:r><w:commentRangeStart w:id=\"3\"/><w:r><w:t>b</w:t></w:r></w:hyperlink><w:r><w:t>c</w:t></w:r>{ends}</w:p>")), [format!("\"bc\" {said}")]);
    assert_eq!(one("<w:p><w:r><w:t>a</w:t></w:r><w:r><w:commentReference w:id=\"3\"/></w:r><w:r><w:t>b</w:t></w:r></w:p>"), [format!("\"\u{fffc}\" {said}")]);
}

#[test]
fn a_document_of_ours_says_what_it_leaves_out() {
    let text = "---\ntitle: A\n---\n\n# Head\n\nA [link](#head) and [^1] twice[^1].\n\n```rust\nx\n```\n\n<div>\n\n> - a\n\n1. one\n\n   | t |\n   |---|\n\n   more\n2. two\n\n[^1]: Note\n\n    | a |\n    |---|\n    | b |\n";
    let written = made(&blocks::read(text).unwrap());
    assert!(written.lost.is_none());
    let mut left: Vec<String> = written.left.into_iter().map(|(what, count)| format!("{count} {what}")).collect();
    left.sort();
    assert_eq!(left, ["1 blocks of HTML, which become a program's text", "1 quotes around more than plain paragraphs", "1 second signs of one note, which become its number", "1 tables in lists, which now stand between them", "1 the languages of programs' texts", "1 what the file says of itself at its beginning"]);
    let document = part(&written.bytes, "word/document.xml");
    assert!(document.contains("<w:bookmarkStart w:id=\"1\" w:name=\"head\"/><w:bookmarkEnd w:id=\"1\"/><w:r><w:t>Head</w:t></w:r>") && document.contains("<w:hyperlink w:anchor=\"head\">"), "{document}");
    // A note may have a table; what an item has after one is no other item.
    assert!(part(&written.bytes, "word/footnotes.xml").contains("<w:tbl>"));
    let again = docx::read(&written.bytes).unwrap();
    let items: Vec<(&str, Option<Option<u32>>)> = again.paragraphs.iter().filter(|p| ["one", "more", "two"].contains(&p.text())).map(|p| (p.text(), p.within.iter().find_map(|frame| match frame { Frame::Item(item) => Some(item.from.map(|from| from as u32)), _ => None }))).collect();
    assert_eq!(items, [("one", Some(Some(1))), ("more", None), ("two", Some(Some(2)))]);
    // A document with nothing in it.
    let empty = made(&Document { paragraphs: vec![Paragraph::default()], ..Document::default() });
    assert!(empty.lost.is_none() && empty.left.is_empty());
    assert_eq!(all(&docx::read(&empty.bytes).unwrap()), ["Body Own page false [] "]);
}

#[test]
fn a_picture_is_as_large_as_it_is() {
    let document = blocks::read("---\nwrite: 2\n---\n\n![a](p.png) and ![b](wide.png){width=50%} and ![c](none.png)\n").unwrap();
    let written = docx::write(&document, None, &|path, _| {
        // The beginning of a PNG, which says so much.
        let (w, h): (u32, u32) = match path { "p.png" => (96, 48), "wide.png" => (5000, 2500), _ => return None };
        Some([&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], &w.to_be_bytes(), &h.to_be_bytes(), &[8, 2, 0, 0, 0]].concat())
    }, NOWHERE).unwrap();
    let xml = part(&written.bytes, "word/document.xml");
    // An inch, half of the text's 6.496 inches, and four inches.
    let sizes: Vec<&str> = xml.match_indices("<wp:extent ").map(|(at, _)| { let tag = &xml[at + 11..]; &tag[..tag.find("/>").unwrap()] }).collect();
    assert_eq!(sizes, ["cx=\"914400\" cy=\"457200\"", "cx=\"2970000\" cy=\"1485000\"", "cx=\"3657600\" cy=\"2743200\""]);
    assert!(written.lost.is_none());
}

/// What was done to words and to ends of paragraphs, as Word has it.
#[test]
fn changes_are_read_and_written() {
    let run = |words: &str| format!("<w:r><w:t>{words}</w:t></w:r>");
    let gone = |words: &str| format!("<w:r><w:delText>{words}</w:delText></w:r>");
    let hand = |what: &str, id: usize, who: &str, inside: &str| format!("<w:{what} w:id=\"{id}\" w:author=\"{who}\" w:date=\"2026-12-26T10:00:00Z\"{}", if inside.is_empty() { "/>".into() } else { format!(">{inside}</w:{what}>") });
    let own = "<w:pPr><w:keepNext/><w:rPr><w:b/></w:rPr></w:pPr>";
    let field = |kind: &str| format!("<w:r><w:fldChar w:fldCharType=\"{kind}\"/></w:r>");
    let body = [
        "<w:p>", &run("One"), &hand("ins", 1, "Ann", &run("two")), &hand("del", 2, "Bob", &(gone("three") + "<w:r><w:rPr><w:b/></w:rPr><w:tab/><w:delText>b</w:delText></w:r>")), "</w:p>",
        "<w:p><w:pPr><w:keepNext/><w:rPr>", &hand("ins", 3, "Ann", ""), &hand("del", 4, "Bob", ""), "<w:b/></w:rPr></w:pPr>", &hand("ins", 5, "Ann", &(run("a") + &hand("del", 6, "Bob", &gone("b")))), "</w:p>",
        "<w:p>", &hand("moveFrom", 7, "Ann", &gone("far")), &hand("moveTo", 8, "Ann", &run("near")), &hand("del", 9, "", &(field("begin") + "<w:r><w:delInstrText> PAGE </w:delInstrText></w:r>" + &field("separate") + &gone("7") + &field("end"))), "</w:p>",
        "<w:p>", own, &run("end"), "</w:p>",
    ].concat();
    let file = holding(&body);
    let document = opened(&file).unwrap();
    assert!(document.source.beside.is_empty() && document.source.fragile.is_empty());
    assert_eq!(all(&document), [
        "Body Own page false [] \"One\" | \"two\" +Ann | \"three\" -Bob | \"\\tb\" -Bob 1",
        "Body Own page false [] \"a\" +Ann | \"b\" +Ann -Bob end +Ann -Bob",
        "Body Own page false [] \"far\" -Ann moved | \"near\" +Ann moved | \"\u{fffc}\" - Count(Page)",
        "Body Own page false [] \"end\"",
    ]);
    // Written anew it is the same but for the numbers.
    let same = |document: &Document| -> String { let written = made(document); assert!(written.lost.is_none() && written.left.is_empty(), "{:?} {:?}", written.lost, written.left); let xml = part(&written.bytes, "word/document.xml"); xml[xml.find("<w:body>").unwrap() + 8..].split("<w:sectPr").next().unwrap().into() };
    assert_eq!(same(&document), body);
    let mut other = document.clone();
    for p in &mut other.paragraphs { p.origin = None; p.rich.push("!", Look::default()); }
    let mut anew = same(&other).replace("<w:r><w:t>!</w:t></w:r></w:p>", "</w:p>");
    for nth in 1..12 { anew = anew.replace(&format!("w:id=\"{}\"", 1_000_000 + nth), "w:id=\"N\""); }
    let mut wanted = body.replace("<w:r><w:rPr><w:b/></w:rPr><w:tab/>", "<w:r><w:rPr><w:b/></w:rPr><w:tab/>").replace("end</w:t></w:r></w:p>", "end!</w:t></w:r></w:p>").replace("<w:delInstrText> PAGE", "<w:delInstrText xml:space=\"preserve\"> PAGE").replace("<w:delText>7<", "<w:delText>1<");
    for nth in 1..12 { wanted = wanted.replace(&format!("w:id=\"{nth}\""), "w:id=\"N\""); }
    assert_eq!(anew, wanted);
}

#[test]
fn the_file_says_whether_changes_are_recorded() {
    let document = Document { paragraphs: vec![Paragraph::default()], recording: true, ..Document::default() };
    let new = made(&document).bytes;
    let settings = |bytes: &[u8]| { let text = part(bytes, "word/settings.xml"); text[text.find("<w:settings").unwrap()..].split_once('>').unwrap().1.trim_end_matches("</w:settings>").to_string() };
    assert!(settings(&new).starts_with("<w:trackRevisions/><w:defaultTabStop"));
    assert!(opened(&new).unwrap().recording);
    let turned = |bytes: &[u8], on: bool| { let mut document = opened(bytes).unwrap(); document.recording = on; let written = made(&document); assert!(written.left.is_empty() && written.lost.is_none()); assert_eq!(opened(&written.bytes).unwrap().recording, on); written.bytes };
    assert!(settings(&turned(&new, false)).starts_with("<w:defaultTabStop"));
    // At its place among those of the file, which stay; what is said already is left as it is.
    let said = |inside: &str| with(&new, &[("word/settings.xml", &format!("<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">{inside}</w:settings>"))]);
    let around = |inside: &str| said(&format!("<w:zoom w:percent=\"90\"/><w:mailMerge><w:query/><w:view/></w:mailMerge>{inside}<w:doNotTrackMoves/><w:compat/>"));
    for (off, on) in [("", "<w:trackRevisions/>"), ("<w:trackRevisions w:val=\"0\"/>", "<w:trackRevisions/>"), ("<w:trackRevisions w:val=\"false\"/>", "<w:trackRevisions/>")] {
        assert!(!opened(&around(off)).unwrap().recording);
        assert_eq!(settings(&turned(&around(off), true)), settings(&around(on)));
        assert_eq!(settings(&turned(&around(off), false)), settings(&around(off)));
    }
    assert_eq!(settings(&turned(&around("<w:trackRevisions w:val=\"true\"></w:trackRevisions>"), false)), settings(&around("")));
    assert_eq!(settings(&turned(&said("<w:compat/>"), true)), "<w:trackRevisions/><w:compat/>");
    // A file without settings gets them, and one whose settings cannot be read says that it cannot.
    let bare = |bytes: &[u8]| { let relations = part(bytes, "word/_rels/document.xml.rels"); let at = relations.find("<Relationship Id=\"rId2\"").unwrap(); let end = at + relations[at..].find("/>").unwrap() + 2; with(bytes, &[("word/_rels/document.xml.rels", &[&relations[..at], &relations[end..]].concat())]) };
    assert!(!opened(&bare(&new)).unwrap().recording);
    let given = turned(&bare(&new), true);
    assert!(part(&given, "word/_rels/document.xml.rels").contains("/relationships/settings\" Target=\"/word/settings2.xml\"") && part(&given, "[Content_Types].xml").contains("PartName=\"/word/settings2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\""));
    let mut odd = opened(&with(&new, &[("word/settings.xml", "")])).unwrap();
    odd.recording = true;
    assert_eq!(made(&odd).left, [("whether changes are recorded".to_string(), 1)]);
}

#[test]
fn rows_say_what_was_done_to_them() {
    let cell = |row: u32, column: u16| Frame::Cell(Cell { table: 1, row, column, down: 1, across: 1, head: false, align: Align::Own, face: 0, spread: 0, walls: 0 });
    let mut document = Document { last: 1, ..Document::default() };
    let hand = |who: &str| Some(Hand { who: who.into(), when: "2026-12-26T10:00:00".into(), moved: false });
    let ids = [Change { came: hand("Ann"), gone: None }, Change { came: None, gone: hand("Bob") }, Change { came: hand("Ann"), gone: hand("Bob") }].map(|change| document.thing(Thing::Change(change)));
    // Put in, taken out, put in and taken out, and one with a cell nobody touched.
    for (row, (one, end)) in [(ids[0], ids[0]), (ids[1], ids[1]), (ids[2], ids[1]), (ids[0], 0)].into_iter().enumerate() {
        for column in 0..2 { let mut p = Paragraph { within: vec![cell(row as u32, column)], end, ..Paragraph::default() }; p.rich.push("a", Look { change: one, ..Look::default() }); document.paragraphs.push(p); }
    }
    document.paragraphs.push(Paragraph::default());
    let written = made(&document);
    assert!(written.lost.is_none() && written.left.is_empty());
    let text = part(&written.bytes, "word/document.xml");
    let rows: Vec<String> = text.split("<w:tr>").skip(1).map(|row| row.split("<w:tc>").next().unwrap().split(" w:id=\"").map(|part| part.split_once("\" ").map_or(part, |(_, more)| more)).collect::<Vec<_>>().join(" ")).collect();
    let told = |what: &str, who: &str| format!("<w:trPr><w:{what} w:author=\"{who}\" w:date=\"2026-12-26T10:00:00Z\"/></w:trPr>");
    assert_eq!(rows, [told("ins", "Ann"), told("del", "Bob"), told("del", "Bob"), String::new()]);
    // Read again and written anew, they say it once.
    let mut again = opened(&written.bytes).unwrap();
    for p in &mut again.paragraphs { p.origin = None; }
    let anew = part(&made(&again).bytes, "word/document.xml");
    assert_eq!((anew.matches("<w:trPr><w:ins ").count(), anew.matches("<w:trPr><w:del ").count()), (1, 2), "{anew}");
}

#[test]
fn files_of_other_programs() {
    let run = |words: &str| format!("<w:r><w:t xml:space=\"preserve\">{words}</w:t></w:r>");
    // Word's: a word in several runs, a link and a control in it, a field in five runs, a field in one, and words that were deleted.
    let field = |kind: &str| format!("<w:r><w:fldChar w:fldCharType=\"{kind}\"/></w:r>");
    let body = ["<w:p w:rsidR=\"00A1\"><w:proofErr w:type=\"spellStart\"/>", &run("Wo"), "<w:r w:rsidR=\"00B2\"><w:t>rd</w:t></w:r><w:proofErr w:type=\"spellEnd\"/><w:sdt><w:sdtPr/><w:sdtContent>", &run(" in"), "</w:sdtContent></w:sdt><w:smartTag w:element=\"a\">", &run(" a place "), "</w:smartTag>",
        &field("begin"), "<w:r><w:instrText> PAGE </w:instrText></w:r>", &field("separate"), &run("12"), &field("end"), "<w:fldSimple w:instr=\"DATE\">", &run("today"), "</w:fldSimple><w:del w:id=\"5\" w:author=\"A\"><w:r><w:delText>gone</w:delText></w:r></w:del>",
        "<w:r><w:tab/><w:t>a</w:t><w:br/><w:t>b</w:t><w:noBreakHyphen/><w:t>c</w:t></w:r></w:p>"].concat();
    let document = opened(&holding(&body)).unwrap();
    assert_eq!(all(&document.clone().loosened(false)), ["Body Own page false [] \"Word in a place \" | \"\u{fffc}\" Count(Page) | \"today\" | \"gone\" -A | \"\\ta\\u{2028}b\u{2011}c\""]);
    let mut other = document;
    other.paragraphs[0].rich.push("!", Look::default());
    other.paragraphs[0].origin = None;
    let new = part(&kept(&other).unwrap(), "word/document.xml");
    for whole in ["<w:sdt><w:sdtPr/><w:sdtContent>", "<w:smartTag w:element=\"a\">", "<w:instrText xml:space=\"preserve\"> PAGE </w:instrText>", "<w:fldSimple w:instr=\"DATE\">", "<w:delText>gone</w:delText>"] { assert!(new.contains(whole), "{whole}\n{new}"); }
    // Cells over others, one that goes further down than its table, and a row that begins later.
    let cell = |more: &str, words: &str| format!("<w:tc><w:tcPr>{more}</w:tcPr><w:p>{}</w:p></w:tc>", run(words));
    let rows = ["<w:tbl><w:tblPr/><w:tblGrid><w:gridCol/><w:gridCol/><w:gridCol/></w:tblGrid><w:tr>", &cell("<w:gridSpan w:val=\"2\"/>", "wide"), &cell("<w:vMerge w:val=\"restart\"/>", "down"), "</w:tr><w:tr>", &cell("", "a"), &cell("", "b"), &cell("<w:vMerge/>", ""), "</w:tr><w:tr><w:trPr><w:gridBefore w:val=\"1\"/></w:trPr>", &cell("", "late"), &cell("<w:vMerge/>", ""), "</w:tr></w:tbl><w:p/>"].concat();
    let table = opened(&holding(&rows)).unwrap();
    let cells: Vec<(u32, u16, u16, u16, &str)> = table.paragraphs.iter().filter_map(|p| match p.within.first() { Some(Frame::Cell(cell)) => Some((cell.row, cell.column, cell.down, cell.across, p.text())), _ => None }).collect();
    assert_eq!(cells, [(0, 0, 1, 2, "wide"), (0, 2, 3, 1, "down"), (1, 0, 1, 1, "a"), (1, 1, 1, 1, "b"), (2, 0, 1, 1, ""), (2, 1, 1, 1, "late")]);
    // A page begins with a break before or after its words, and with what a paragraph says of itself.
    let page = "<w:r><w:br w:type=\"page\"/></w:r>";
    let pages = ["<w:p>", page, &run("a"), "</w:p><w:p>", &run("b"), page, "</w:p><w:p>", &run("c"), "</w:p><w:p><w:pPr><w:pageBreakBefore/></w:pPr>", &run("d"), "</w:p>"].concat();
    let begin = |file: &str| plain(file).iter().map(|line| line.contains("page true")).collect::<Vec<_>>();
    assert_eq!(begin(&pages), [true, false, true, true]);
    // The end of a column is that of a page, unless there are several.
    let columns = pages.replace("w:type=\"page\"", "w:type=\"column\"");
    assert_eq!(begin(&columns), [true, false, true, true]);
    assert_eq!(begin(&(columns + "<w:sectPr><w:cols w:num=\"2\"/></w:sectPr>")), [false, false, false, true]);
    // When the paragraph with the last columns goes, a break that stays is that of a page.
    let mut two = opened(&holding(&["<w:p>", &run("a"), "</w:p><w:p>", &page.replace("page", "column"), &run("b"), "</w:p><w:p><w:pPr><w:sectPr><w:cols w:num=\"2\"/></w:sectPr></w:pPr>", &run("c"), "</w:p><w:p>", &run("d"), "</w:p>"].concat())).unwrap();
    let pages = |document: &Document| document.paragraphs.iter().map(|p| p.page.on()).collect::<Vec<_>>();
    // The section after it begins one, as it says nothing else.
    assert_eq!(pages(&two), [false, false, false, true]);
    two.paragraphs.remove(2);
    assert_eq!(pages(&opened(&kept(&two).unwrap()).unwrap()), [false, true, true]);
    // One whose style begins a page may say that it does not, and one may begin a page by a style that is not its kind's.
    let styles = part(&holding(""), "word/styles.xml").replace("</w:styles>", "<w:style w:type=\"paragraph\" w:styleId=\"New\"><w:name w:val=\"New\"/><w:pPr><w:pageBreakBefore/><w:outlineLvl w:val=\"0\"/></w:pPr></w:style></w:styles>");
    let of = |more: &str, words: &str| format!("<w:p><w:pPr>{more}</w:pPr>{}</w:p>", run(words));
    let body = [of("", "one"), of("<w:pStyle w:val=\"New\"/>", "two"), of("<w:pStyle w:val=\"New\"/><w:pageBreakBefore w:val=\"0\"/>", "three"), of("<w:pStyle w:val=\"New\"/>", "four, which most of the headings are as"), of("<w:outlineLvl w:val=\"0\"/>", "five")].concat();
    let document = opened(&with(&holding(&body), &[("word/styles.xml", &styles)])).unwrap();
    let begins = |document: &Document| document.paragraphs.iter().map(|p| usual::begins(&document.styles, p)).collect::<Vec<_>>();
    assert_eq!((begins(&document), document.styles.of(crate::styles::HEADING).page), (vec![false, true, false, true, false], true));
    // It stays so in files written anew, and one that is changed says no more than it has to.
    for format in [Format::Docx, Format::Markdown] {
        let mut other = document.clone();
        for paragraph in &mut other.paragraphs { paragraph.origin = None; }
        let bytes = if format == Format::Docx { kept(&other).unwrap() } else { crate::writing::write(&other).text.into_bytes() };
        assert_eq!(begins(&crate::files::read(&bytes).unwrap().0), [false, true, false, true, false]);
    }
    let mut other = document.clone();
    for (nth, page) in [(1, Some(false)), (2, None)] { (other.paragraphs[nth].own.page, other.paragraphs[nth].origin) = (page, None); }
    let bytes = kept(&other).unwrap();
    assert_eq!(begins(&opened(&bytes).unwrap()), [false, false, true, true, false]);
    let new = part(&bytes, "word/document.xml");
    assert!(new.contains("<w:pStyle w:val=\"New\"/><w:pageBreakBefore w:val=\"0\"/></w:pPr><w:r><w:t>two") && new.contains("<w:pStyle w:val=\"New\"/></w:pPr><w:r><w:t>three"), "{new}");
    // A list of contents or of figures is one thing, though its paragraphs have stops for their tabs; other words before it part it.
    let entry = |from: &str, words: &str, to: &str| ["<w:p><w:pPr><w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"9318\"/></w:tabs></w:pPr>", from, &run(words), "<w:r><w:tab/></w:r>", &run("5"), to, "</w:p>"].concat();
    let begins = [&field("begin"), "<w:r><w:instrText xml:space=\"preserve\"> TOC \\h \\z \\c \"Figure\" </w:instrText></w:r>", &field("separate")].concat();
    let list = [entry(&begins, "Figure 1", ""), entry("", "Figure 2", &field("end"))].concat();
    let found = opened(&holding(&(list.clone() + "<w:p>" + &run("on") + "</w:p>"))).unwrap();
    assert_eq!(found.paragraphs.iter().map(|p| p.kind).collect::<Vec<_>>(), [Kind::Kept, Kind::Body]);
    assert_eq!(opened(&holding(&list.replacen("<w:r>", &(run("See: ") + "<w:r>"), 1))).unwrap().paragraphs.iter().map(|p| p.kind).collect::<Vec<_>>(), [Kind::Body, Kind::Body]);
    // A sign of a note that is its own stands in the note's run, whatever letter it is.
    let sample = std::fs::read(SAMPLE).unwrap();
    for sign in ["*", "\u{2020}"] {
        let own = part(&sample, "word/document.xml").replace("<w:footnoteReference w:id=\"2\"/></w:r>", &format!("<w:footnoteReference w:customMarkFollows=\"1\" w:id=\"2\"/><w:t>{sign}</w:t></w:r>"));
        let mut document = opened(&with(&sample, &[("word/document.xml", &own)])).unwrap();
        for paragraph in &mut document.paragraphs { paragraph.origin = None; }
        assert!(part(&kept(&document).unwrap(), "word/document.xml").contains(&format!("w:id=\"2\"/><w:t>{sign}</w:t></w:r>")));
    }
}

#[test]
fn a_strict_file_stays_one() {
    let sample = std::fs::read(SAMPLE).unwrap();
    let strict = |text: String| text.replace("http://schemas.openxmlformats.org/wordprocessingml/2006/main", "http://purl.oclc.org/ooxml/wordprocessingml/main").replace("http://schemas.openxmlformats.org/officeDocument/2006/relationships", "http://purl.oclc.org/ooxml/officeDocument/relationships");
    let parts: Vec<(&str, String)> = ["word/document.xml", "word/styles.xml", "word/numbering.xml", "word/footnotes.xml", "_rels/.rels", "word/_rels/document.xml.rels"].map(|name| (name, strict(part(&sample, name)))).to_vec();
    let bytes = with(&sample, &parts.iter().map(|(name, text)| (*name, &text[..])).collect::<Vec<_>>());
    let mut document = opened(&bytes).unwrap();
    assert_eq!(all(&document.clone().loosened(false)), all(&opened(&sample).unwrap().loosened(false)));
    let link = document.thing(Thing::Link { to: "https://example.org/b".into(), title: String::new() });
    document.paragraphs[0].rich.push("!", Look { link, ..Look::default() });
    document.paragraphs[0].origin = None;
    let written = kept(&document).unwrap();
    let relations = part(&written, "word/_rels/document.xml.rels");
    assert!(relations.contains("Type=\"http://purl.oclc.org/ooxml/officeDocument/relationships/hyperlink\" Target=\"https://example.org/b\" TargetMode=\"External\"") && !relations.contains("schemas.openxmlformats.org/officeDocument"), "{relations}");
}

#[test]
fn programs_signatures_and_kinds_do_not_go_along() {
    let sample = std::fs::read(SAMPLE).unwrap();
    let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    for other in ["application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml", "application/vnd.ms-word.document.macroEnabled.main+xml", "application/vnd.ms-word.template.macroEnabledTemplate.main+xml"] {
        let types = part(&sample, "[Content_Types].xml");
        assert_eq!(types.matches(kind).count(), 1);
        let types = types.replace(kind, other).replace("</Types>", "<Override PartName=\"/word/vbaProject.bin\" ContentType=\"application/vnd.ms-office.vbaProject\"/></Types>");
        let leads = part(&sample, "word/_rels/document.xml.rels").replace("</Relationships>", "<Relationship Id=\"rIdV\" Type=\"http://schemas.microsoft.com/office/2006/relationships/vbaProject\" Target=\"vbaProject.bin\"/></Relationships>");
        let root = part(&sample, "_rels/.rels").replace("</Relationships>", &format!("<Relationship Id=\"rIdT\" Type=\"{}/metadata/thumbnail\" Target=\"docProps/thumbnail.jpeg\"/><Relationship Id=\"rIdO\" Type=\"{}/digital-signature/origin\" Target=\"_xmlsignatures/origin.sigs\"/></Relationships>", office.replace("officeDocument", "package"), office.replace("officeDocument", "package")));
        let bytes = with(&sample, &[("[Content_Types].xml", &types), ("word/_rels/document.xml.rels", &leads), ("_rels/.rels", &root), ("word/vbaProject.bin", "x"), ("docProps/thumbnail.jpeg", "x"), ("_xmlsignatures/origin.sigs", "")]);
        let written = made(&opened(&bytes).unwrap());
        assert_eq!(written.left, [("programs of its own".to_string(), 1)]);
        let files = package::Files::open(&written.bytes, 1 << 26, "broken").unwrap();
        assert!(files.archive.entries().all(|entry| !["vba", "thumbnail", "_xmlsignatures"].iter().any(|name| entry.name.contains(name))));
        let types = part(&written.bytes, "[Content_Types].xml");
        assert!(types.matches(&format!("<Override PartName=\"/word/document.xml\" ContentType=\"{kind}\"/>")).count() == 1 && !types.contains(other) && !types.contains("vba"), "{types}");
        assert_eq!(part(&written.bytes, "_rels/.rels"), part(&sample, "_rels/.rels"));
        assert_eq!(part(&written.bytes, "word/_rels/document.xml.rels"), part(&sample, "word/_rels/document.xml.rels"));
    }
}

#[test]
fn what_is_refused() {
    let sample = std::fs::read(SAMPLE).unwrap();
    let refused = |bytes: &[u8]| docx::read(bytes).err();
    assert_eq!(refused(b"PK\x03\x04 and no more"), Some("this is no whole .docx file"));
    assert_eq!(refused(&sample[..sample.len() - 40]), Some("this is no whole .docx file"));
    assert_eq!(refused(&holding("<w:p><w:r><w:t>a</w:r></w:p>")), Some("the file is damaged"));
    assert_eq!(refused(&holding(&"<w:tbl><w:tr><w:tc>".repeat(500))), Some("the file is nested too deep"));
    for (main, why) in [("<w:other/>", "this is no text of the kind write knows"), ("<x:workbook/>", "this is a workbook, which calc opens"), ("<p:presentation/>", "this is a presentation, which write does not read")] { assert_eq!(refused(&with(&sample, &[("word/document.xml", main)])), Some(why)); }
    let wide = format!("<w:tbl><w:tblGrid/>{}</w:tbl>", "<w:tr><w:tc><w:tcPr><w:gridSpan w:val=\"1000\"/></w:tcPr><w:p/></w:tc></w:tr>".repeat(1000));
    assert!(matches!(refused(&holding(&wide)), None | Some("the file has too large a table")));
    // As `write` says it of files that are of another kind.
    for (bytes, why) in [(&b"{\\rtf1 a}"[..], "this is an .rtf file, which write does not read"), (b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 and more", "this is an old Word file, .doc: `read` shows those")] { assert_eq!(files::read(bytes).err().unwrap(), why); }
}

/// What the worker answers is the document it read; anything else that comes is refused, or can be shown and written.
#[test]
fn a_reader_is_not_trusted() {
    let sample = std::fs::read(SAMPLE).unwrap();
    let mut good = 0;
    for seed in 1..=rounds(300) {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let bytes = if seed % 2 == 0 { sample.clone() } else { made(&any(seed)).bytes };
        let read = files::read(&bytes);
        let mut answer = wire::put(&read);
        assert_eq!(format!("{:?}", wire::take(&answer)), format!("{read:?}"));
        for _ in 0..1 + dice.roll(4) { let at = dice.roll(answer.len()); answer[at] = if dice.roll(2) == 0 { answer[at].wrapping_add(1) } else { dice.roll(256) as u8 }; }
        let Ok((mut document, _)) = wire::take(&answer) else { continue };
        good += 1;
        if document.source.format == Format::Docx { document.source.package = bytes; }
        for format in [Format::Docx, Format::Odt, Format::Markdown] { let _ = files::written(&document, format, None, NONE, NOWHERE); }
        for paragraph in &mut document.paragraphs { paragraph.origin = None; }
        let _ = files::written(&document, Format::Docx, None, NONE, NOWHERE);
    }
    assert!(good > 20, "{good}");
}

/// The notes of a file may stand in it in another order than their signs in the text.
#[test]
fn notes_in_another_order_come_from_the_reader() {
    let document = blocks::read("One[^a] and two[^b] and three[^c]\n\n[^a]: First\n\n[^b]: Second\n\n[^c]: Third\n").unwrap();
    let bytes = made(&document).bytes;
    let text = part(&bytes, "word/document.xml");
    let ids: Vec<&str> = text.split("<w:footnoteReference w:id=\"").skip(1).map(|rest| &rest[..rest.find('"').unwrap()]).collect();
    assert_eq!(ids.len(), 3);
    let sign = |id: &str| format!("<w:footnoteReference w:id=\"{id}\"");
    let turned = text.replace(&sign(ids[0]), "FIRST").replace(&sign(ids[2]), &sign(ids[0])).replace("FIRST", &sign(ids[2]));
    let bytes = with(&bytes, &[("word/document.xml", &turned)]);
    let said = |document: &Document| document.paragraphs.iter().filter(|p| matches!(p.within[..], [Frame::Note(_)])).map(|p| p.text().to_string()).collect::<Vec<_>>();
    let read = files::read(&bytes);
    assert_eq!(format!("{:?}", wire::take(&wire::put(&read))), format!("{read:?}"));
    let mut document = opened(&bytes).unwrap();
    assert_eq!(said(&document), ["Third", "Second", "First"]);
    // So it is after a change too, and a place in a note that another one has is not taken.
    document.paragraphs[0].rich.push(" more", Look::default());
    document.paragraphs[0].origin = None;
    assert_eq!(said(&opened(&made(&document).bytes).unwrap()), ["Third", "Second", "First"]);
    let mut read = files::read(&bytes).unwrap();
    let blocks = &mut read.0.source.blocks;
    let (one, two) = (blocks.len() - 2, blocks.len() - 1);
    assert!(blocks[one].whole.start >= blocks[two].whole.end);
    blocks[two].whole.end = blocks[one].whole.start + 1;
    assert!(wire::take(&wire::put(&Ok(read))).is_err());
}

#[test]
fn broken_files_end_nothing() {
    let sample = std::fs::read(SAMPLE).unwrap();
    let names = ["word/document.xml", "word/document.xml", "word/document.xml", "word/styles.xml", "word/numbering.xml", "word/footnotes.xml", "word/_rels/document.xml.rels", "[Content_Types].xml"];
    let mut good = 0;
    for seed in 1..=rounds(400) {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let name = *dice.one(&names);
        let bytes = with(&sample, &[(name, &broken(&mut dice, &part(&sample, name)))]);
        let Ok(document) = opened(&bytes) else { continue };
        good += 1;
        let mut anew = document.clone();
        for paragraph in &mut anew.paragraphs { paragraph.origin = None; }
        for document in [document, anew] { let _ = docx::write(&document, None, NONE, NOWHERE); }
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
    let written = made(&document);
    timed("written", begun);
    assert_eq!(written.left.iter().any(|(what, _)| what == office::LONG), docx::read(&written.bytes).is_err());
    if !written.left.is_empty() { return; }
    println!("{} paragraphs, {} bytes, the text {} bytes, lost {:?}", document.paragraphs.len(), written.bytes.len(), part(&written.bytes, "word/document.xml").len(), written.lost);
    let begun = std::time::Instant::now();
    let mut again = opened(&written.bytes).unwrap();
    timed("read", begun);
    let begun = std::time::Instant::now();
    assert!(made(&again).lost.is_none());
    timed("left as it is", begun);
    let nth = again.paragraphs.len() / 2;
    again.paragraphs[nth].rich.push("x", Look::default());
    again.paragraphs[nth].origin = None;
    let begun = std::time::Instant::now();
    assert!(made(&again).lost.is_none());
    timed("one word more", begun);
}

/// A document without what is told beside its text: how large pictures are, and where they and boxes stand.
fn undrawn(mut document: Document) -> Document {
    for thing in &mut document.things { if let Thing::Image { width, site, pose, .. } = thing { (*width, *site, *pose) = Default::default(); } }
    unboxed(document)
}

/// How the boxes of a document stand and look that was written, and how they do now: a height that is the least one is not said there.
fn standing(document: &Document, again: &Document) -> Vec<(Boxed, Boxed)> {
    let fitted = office::fitted(document, Format::Docx);
    let signs = |of: &Document| -> Vec<Id> { of.paragraphs.iter().flat_map(|p| p.rich.runs.iter().map(|run| run.look.object)).filter(|id| matches!(of.get(*id), Some(Thing::Box(_)))).collect() };
    let (was, now) = (signs(&fitted.document), signs(again));
    assert_eq!(was.len(), now.len());
    let low = |mut one: Boxed| { one.name.clear(); if matches!(one.walls.high, walls::High::Least(_)) { one.walls.high = walls::High::Own; } one };
    was.iter().zip(now).map(|(was, now)| (low(fitted.looks[was].clone()), match again.get(now) { Some(Thing::Box(one)) => low(one.clone()), _ => unreachable!() })).collect()
}

#[test]
fn any_document_is_written_and_read_again() {
    let mut bad = 0;
    for seed in 1..=rounds(1200) {
        let document = any(seed);
        let written = made(&document);
        if written.lost.is_some() {
            bad += 1;
            if bad > 3 { continue; }
            let document = least(document, |document| made(document).lost.is_some());
            let written = made(&document);
            let (wanted, again) = (office::fitted(&document, Format::Docx).wanted(), undrawn(docx::read(&written.bytes).unwrap()));
            let nth = wanted.differs(&again).unwrap_or(0);
            let content = part(&written.bytes, "word/document.xml");
            println!("SEED {seed} paragraph {nth}\n{}\nWANT {}\n     {:?}\nGOT  {}\n     {:?}\n", &content[content.find("<w:body").unwrap()..], if nth < wanted.paragraphs.len() { said(&wanted, nth) } else { String::new() }, wanted.paragraphs.get(nth), if nth < again.paragraphs.len() { said(&again, nth) } else { String::new() }, again.paragraphs.get(nth));
            continue;
        }
        // What was read is left as it is, and boxes stand and look as they did.
        let again = opened(&written.bytes).unwrap();
        for (wanted, got) in standing(&document, &again) { assert_eq!(got, wanted, "seed {seed}"); }
        let more = made(&again);
        assert!(more.lost.is_none() && more.left.is_empty(), "seed {seed} {:?}", more.left);
        assert_eq!(again.recording, document.recording, "seed {seed}");
        for name in ["word/document.xml", "word/styles.xml"] { assert_eq!(part(&more.bytes, name), part(&written.bytes, name), "seed {seed}"); }
        // The same without what the file has of it.
        let mut anew = again.clone();
        for paragraph in &mut anew.paragraphs { paragraph.origin = None; }
        assert!(made(&anew).lost.is_none(), "seed {seed}");
    }
    assert_eq!(bad, 0, "documents that lost something");
}

/// Every comment comes back, on the words it was on.
#[test]
fn comments_of_dice_come_back() {
    let mut met = 0;
    for seed in 1..=rounds(1200) {
        let mut document = any(seed);
        // A comment stays in the text or in the note it begins in, and none is in a head or a foot of pages.
        comments::storied(&mut document, |_| false);
        let written = made(&document);
        let again = docx::read(&written.bytes).unwrap();
        for p in document.paragraphs.iter_mut().filter(|p| ends::of(p).is_some()) { for run in &mut p.rich.runs { run.look.said = 0; } }
        for name in package::Files::open(&written.bytes, 1 << 26, "broken").unwrap().archive.entries().map(|entry| entry.name) { if name.starts_with("word/header") || name.starts_with("word/footer") { assert!(!part(&written.bytes, name).contains("comment"), "seed {seed}"); } }
        // Notes without a sign are left out, a second sign becomes a number, and references may become words, and that is told.
        if written.left.iter().any(|(what, _)| what.contains("note") || what.starts_with("references")) { continue; }
        // Without the signs of things and spaces, of which not all have a place there.
        let [mut was, mut now] = [&document, &again].map(|document| talks(document).iter().map(|talk| talk.replace('\u{FFFC}', "").replace("\\n", " ").replace([' ', '/'], "")).collect::<Vec<_>>());
        met += was.len();
        was.sort();
        now.sort();
        assert_eq!(now, was, "seed {seed}\n{:?}\n{}\n{}", written.left, all(&document).join("\n"), all(&again).join("\n"));
    }
    assert!(met > 300 || rounds(1200) < 1200, "{met}");
}

/// What was changed is there, and the blocks nobody touched are the file's own.
fn kept(document: &Document) -> Result<Vec<u8>, String> {
    let fitted = office::fitted(document, Format::Docx);
    let written = docx::write(document, None, NONE, NOWHERE).map_err(String::from)?;
    if written.lost.is_some() { let other = docx::read(&written.bytes)?; let wanted = fitted.wanted(); let nth = wanted.differs(&other).unwrap_or(0); let of = |document: &Document| if nth < document.paragraphs.len() { said(document, nth) } else { "none".into() }; return Err(format!("paragraph {nth} of {}/{}\n  WANT {}\n  GOT  {}", wanted.paragraphs.len(), other.paragraphs.len(), of(&wanted), of(&other))); }
    let files = package::Files::open(&written.bytes, 1 << 26, "broken").unwrap();
    let names: Vec<&str> = files.archive.entries().map(|entry| entry.name).filter(|name| name.ends_with(".xml")).collect();
    let content: String = names.iter().filter_map(|name| files.read(name).ok()?).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).collect();
    let mut others = 0;
    for &block in &fitted.intact { let bytes = &document.source.text[document.source.blocks[block].bytes.clone()]; if !content.contains(bytes) { others += 1; if std::env::var("MIND_OTHERS").is_ok() { println!("another one: {}", bytes.chars().take(600).collect::<String>()); } } }
    OTHERS.fetch_add(others, std::sync::atomic::Ordering::Relaxed);
    WHOLE.fetch_add(fitted.intact.len(), std::sync::atomic::Ordering::Relaxed);
    Ok(written.bytes)
}
static OTHERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static WHOLE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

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
            let before = OTHERS.load(std::sync::atomic::Ordering::Relaxed);
            // MIND_ROUND: one of them, which is written with the whole of what is wanted.
            if let Ok(only) = std::env::var("MIND_ROUND") {
                if only.parse() != Ok(round) { continue; }
                for (nth, line) in self::all(&office::fitted(&other, Format::Docx).wanted()).iter().enumerate() { println!("{nth:4} {}", line.chars().take(260).collect::<String>()); }
                let bytes = docx::write(&other, None, NONE, NOWHERE).unwrap().bytes;
                println!("--- {}", part(&bytes, "word/document.xml"));
                for (nth, line) in self::all(&docx::read(&bytes).unwrap()).iter().enumerate() { println!("{nth:4} {}", line.chars().take(260).collect::<String>()); }
            }
            match std::panic::catch_unwind(|| kept(&other)).unwrap_or(Err("PANIC".into())) { Ok(bytes) => { good += 1; if let (0, Ok(to)) = (round, std::env::var("MIND_TO")) { std::fs::write(format!("{to}/{nth:04}.docx"), bytes).unwrap(); } } Err(why) => println!("{path} {round}: {}", why.chars().take(1500).collect::<String>()) }
            let anew = OTHERS.load(std::sync::atomic::Ordering::Relaxed) - before;
            if anew > 9 { println!("{path} {round}: {anew} blocks nobody touched are written anew"); }
        }
    }
    println!("{good} of {all} changed without a loss; {} of {} blocks nobody touched are written anew", OTHERS.load(std::sync::atomic::Ordering::Relaxed), WHOLE.load(std::sync::atomic::Ordering::Relaxed));
}

/// MIND_TO: a directory that documents of dice are written to, for other programs to read.
#[test]
#[ignore]
fn dice_are_written() { for seed in 1..=rounds(200) { std::fs::write(format!("{}/{seed:05}.docx", std::env::var("MIND_TO").unwrap()), made(&any(seed)).bytes).unwrap(); } }

/// MIND_FILES: a list of files by other programs. Each is written as it was, and anew.
#[test]
#[ignore]
fn files_are_left_as_they_were_and_written_anew() {
    let (mut all, mut good, mut same_ones) = (0, 0, 0);
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let bytes = std::fs::read(path).unwrap();
        let begun = std::time::Instant::now();
        let Ok(document) = opened(&bytes) else { continue };
        all += 1;
        let done = std::panic::catch_unwind(|| {
            let same = match docx::write(&document, None, NONE, NOWHERE) { Ok(same) => same, Err(why) => { println!("{path}: {why}"); return (false, false); } };
            let again = docx::read(&same.bytes).unwrap();
            let stays = again.source.text == document.source.text && same.lost.is_none() && same.left.iter().all(|(what, _)| what == "programs of its own");
            if !stays { println!("{path}: not left as it was, lost {:?} left {:?}", same.lost, same.left); }
            let mut anew = document.clone();
            for paragraph in &mut anew.paragraphs { paragraph.origin = None; }
            let written = docx::write(&anew, None, NONE, NOWHERE).unwrap();
            if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{nth:04}.docx"), &written.bytes).unwrap(); }
            let (was, now) = (talks(&document), talks(&docx::read(&written.bytes).unwrap()));
            if was != now { println!("{path}: its comments\n  WANT {was:?}\n  GOT  {now:?}"); }
            if written.lost.is_some() {
                let (one, other) = (office::fitted(&anew, Format::Docx).wanted(), undrawn(docx::read(&written.bytes).unwrap()));
                let at = one.differs(&other).unwrap_or(0);
                let of = |document: &Document| if at < document.paragraphs.len() { said(document, at) } else { "none".into() };
                println!("{path}: paragraph {at} of {}/{}\n  WANT {}\n  GOT  {}", one.paragraphs.len(), other.paragraphs.len(), of(&one), of(&other));
            }
            (stays, written.lost.is_none())
        });
        let took = begun.elapsed().as_millis();
        if took > 2000 { println!("{path}: {took} ms"); }
        match done { Ok((stays, whole)) => { same_ones += usize::from(stays); good += usize::from(whole); } Err(_) => println!("{path}: PANIC") }
    }
    println!("{same_ones} of {all} left as they were, {good} written anew without a loss");
}

/// MIND_FILES: a list of files by other programs, which are read.
#[test]
#[ignore]
fn files_are_read() {
    let (mut all, mut good) = (0, 0);
    let mut fragile = std::collections::BTreeMap::new();
    let mut kept = std::collections::BTreeMap::new();
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        all += 1;
        let bytes = std::fs::read(path).unwrap();
        let begun = std::time::Instant::now();
        let read = std::panic::catch_unwind(|| opened(&bytes));
        let took = begun.elapsed().as_millis();
        if took > 300 { println!("{path}: {took} ms"); }
        match read {
            Err(_) => println!("{path}: PANIC"),
            Ok(Err(why)) => println!("{path}: {why}"),
            Ok(Ok(document)) => {
                good += 1;
                let mut here = std::collections::BTreeSet::new();
                for (_, what) in &document.source.fragile { if here.insert(what.clone()) { *fragile.entry(what.clone()).or_insert(0) += 1; } }
                let mut here = std::collections::BTreeSet::new();
                for thing in &document.things { if let Thing::Kept(thing) = thing { let what = format!("{} {:?}{}{}", thing.what, thing.stands, match thing.drawn.as_ref() { Some(figure) if figure.whole => ", drawn", Some(_) => ", drawn but for a part", None => "" }, if thing.what == "something else" { format!(" {}", thing.file.split([' ', '>', '/']).next().unwrap()) } else { String::new() }); if here.insert(what.clone()) { *kept.entry(what).or_insert(0) += 1; } } }
                let boxes = document.things.iter().filter(|thing| matches!(thing, Thing::Box(_))).count();
                for thing in &document.things { if let Thing::Kept(Kept { drawn: Some(figure), .. }) = thing { *kept.entry(format!("drawn, all: {}", if figure.whole { "whole" } else { "but for a part" })).or_insert(0) += 1; } }
                if boxes > 0 { *kept.entry("boxes, files with".into()).or_insert(0) += 1; *kept.entry("boxes, all".into()).or_insert(0) += boxes; if std::env::var("MIND_ALL").is_ok() { println!("BOXES {boxes} {path}"); } }
            }
        }
    }
    println!("{good} of {all} read\nfragile {fragile:#?}\nkept {kept:#?}");
}

/// MIND_FILE: a file whose paragraphs are shown.
#[test]
#[ignore]
fn shown() {
    let document = opened(&std::fs::read(std::env::var("MIND_FILE").unwrap()).unwrap()).unwrap();
    let document = if std::env::var("MIND_ALL").is_ok() { document } else { document.loosened(false) };
    for (nth, line) in self::all(&document).iter().enumerate() { println!("{nth:4} {line}"); }
    println!("beside {:?}\nfragile {:?}", document.source.beside, document.source.fragile);
}

/// MIND_FILES, MIND_TO: the words of each file once all changes are accepted, and once they are taken back.
#[test]
#[ignore]
fn files_are_settled() {
    let to = std::env::var("MIND_TO").unwrap();
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let Ok(document) = opened(&std::fs::read(path).unwrap()) else { continue };
        for (accept, name) in [(true, "accept"), (false, "reject")] {
            let mut editor = Editor::new(document.clone());
            let count = editor.settle_all(accept);
            if accept { println!("{path}: {count:?}"); assert!(editor.document.same(&changes::accepted(document.clone()))); }
            let written = docx::write(&editor.document, None, NONE, NOWHERE).unwrap();
            if let Some(at) = written.lost { println!("{path} {name}: paragraph {at}\n  WANT {}\n  GOT  {}", said(&office::fitted(&editor.document, Format::Docx).wanted(), at), said(&docx::read(&written.bytes).unwrap(), at)); }
            std::fs::write(format!("{to}/{nth:04}.{name}.docx"), &written.bytes).unwrap();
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
        let written = match docx::write(&document, None, NONE, NOWHERE) { Ok(written) => written, Err(why) => { println!("{path}: {why}"); continue } };
        all += 1;
        on += usize::from(!document.recording);
        let again = opened(&written.bytes);
        let told = again.as_ref().is_ok_and(|again| again.recording == document.recording && again.same(&document));
        if !told || written.lost.is_some() || !written.left.is_empty() { println!("{path}: lost {:?} left {:?} {}", written.lost, written.left, again.err().unwrap_or("")); }
        if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{nth:04}.docx"), &written.bytes).unwrap(); }
    }
    println!("{all} files, {on} of them recorded changes");
}

/// MIND_FILES, MIND_TO: the words of each file as a text of its own.
#[test]
#[ignore]
fn words_of_files() {
    let to = std::env::var("MIND_TO").unwrap();
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let Ok(document) = opened(&std::fs::read(path).unwrap()) else { continue };
        let mut out = String::new();
        for p in &document.paragraphs {
            for (range, look) in p.rich.spans() { match document.get(look.object) { Some(Thing::Kept(kept)) => out.push_str(&if matches!(kept.stands, Stands::Words) { kept.words.clone() } else if kept.stands == Stands::Block { let xml = docx::reading::plain(&kept.file, usize::MAX); format!(" {xml} ") } else { format!(" {} ", if kept.what == "change" || kept.what == "comment" { String::new() } else { docx::reading::plain(&kept.file, usize::MAX) }) }), Some(_) => out.push(' '), None => out.push_str(&p.rich.text[range]) } }
            out.push('\n');
        }
        std::fs::write(format!("{to}/{nth:04}.txt"), out).unwrap();
    }
}

/// MIND_FILE, MIND_TO: a text or a file that is written as a .docx one, or as an .odt one.
#[test]
#[ignore]
fn turned() {
    let path = std::env::var("MIND_FILE").unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let mut document = match path.rsplit('.').next().unwrap() { "docx" => opened(&bytes).unwrap(), "odt" => odt::read(&bytes).unwrap(), _ => blocks::read(core::str::from_utf8(&bytes).unwrap()).unwrap() };
    if std::env::var("MIND_ANEW").is_ok() { for paragraph in &mut document.paragraphs { paragraph.origin = None; } }
    let to = std::env::var("MIND_TO").unwrap();
    // The pictures it names are beside it.
    let beside = |name: &str, most: usize| std::fs::read(std::path::Path::new(&path).parent()?.join(name)).ok().filter(|bytes| bytes.len() <= most);
    if to.ends_with(".odt") { return std::fs::write(to, odt::write(&document, None, &beside, NOWHERE).unwrap().bytes).unwrap(); }
    let written = docx::write(&document, None, &beside, NOWHERE).unwrap();
    println!("left {:?}\nlost {:?}", written.left, written.lost);
    if written.lost.is_some() {
        let (wanted, again) = (office::fitted(&document, Format::Docx).wanted(), undrawn(docx::read(&written.bytes).unwrap()));
        for nth in wanted.unlike(&again).into_iter().take(3) { println!("WANT {}\nGOT  {}", said(&wanted, nth), said(&again, nth)); }
    }
    std::fs::write(std::env::var("MIND_TO").unwrap(), &written.bytes).unwrap();
}
