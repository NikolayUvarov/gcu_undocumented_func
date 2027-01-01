//! How the styles of office files make their kinds of paragraphs look (258-APP-0356), for tests/write_screen_host.rs: read into
//! the table of looks, and changed in the file by it.
use super::*;
use crate::office::looks::{letters, same};
use crate::office::{Written, UNSTYLED};
use crate::styles::{Font, Line, Styles, BODY, CODE, HEADING, SORTS};

pub const NONE: &dyn Fn(&str, usize) -> Option<Vec<u8>> = &|_, _| None;
pub const KINDS: [Format; 2] = [Format::Docx, Format::Odt];
pub fn made(document: &Document, format: Format) -> Written { if format == Format::Odt { odt::write(document, None, NONE, NOWHERE).unwrap() } else { docx::write(document, None, NONE, NOWHERE).unwrap() } }
pub fn opened(bytes: &[u8], format: Format) -> Document { let mut document = if format == Format::Odt { odt::read(bytes).unwrap() } else { docx::read(bytes).unwrap() }; document.source.package = bytes.to_vec(); document }
pub fn part(bytes: &[u8], name: &str) -> String { String::from_utf8(package::Files::open(bytes, 1 << 26, "broken").unwrap().read(name).unwrap().unwrap()).unwrap() }
pub fn with(bytes: &[u8], parts: &[(&str, &str)]) -> Vec<u8> {
    let files = package::Files::open(bytes, 1 << 26, "broken").unwrap();
    let mut out = deflate::Archive::new(None);
    for entry in files.archive.entries().filter(|entry| !entry.is_dir() && !parts.iter().any(|(name, _)| *name == entry.name)) { out.file(entry.name, false); out.write(&files.read(entry.name).unwrap().unwrap()); }
    for (name, text) in parts { out.file(name, true); out.write(text.as_bytes()); }
    out.finish()
}
pub fn sheet(format: Format) -> &'static str { if format == Format::Odt { "styles.xml" } else { "word/styles.xml" } }
pub fn text(format: Format) -> &'static str { if format == Format::Odt { "content.xml" } else { "word/document.xml" } }
/// Two texts are the same, or where they begin to differ is shown.
pub fn are_same(is: &str, was: &str, why: &str) {
    let Some(at) = is.bytes().zip(was.bytes()).position(|(a, b)| a != b).or((is.len() != was.len()).then(|| is.len().min(was.len()))) else { return };
    let near = |text: &str| String::from_utf8_lossy(&text.as_bytes()[at.saturating_sub(250)..(at + 250).min(text.len())]).into_owned();
    panic!("{why}\n--- is\n{}\n--- was\n{}", near(is), near(was));
}
pub fn told(written: &Written) -> bool { written.left.iter().any(|(what, _)| what == UNSTYLED) }
/// What each kind has of its own, in words.
pub fn words(styles: &Styles) -> String { styles.said().iter().map(|(name, words)| format!("{name}: {words}\n")).collect() }
/// One style of a file, by the words its first tag has.
pub fn style<'a>(xml: &'a str, id: &str, end: &str) -> &'a str { let at = xml.find(id).unwrap_or_else(|| panic!("no {id}")); let from = xml[..at].rfind('<').unwrap(); &xml[from..from + xml[from..].find(end).unwrap() + end.len()] }

const ALL: &str = "{.title}\nA title\n\n# One\n\n## Two\n\n### Three\n\n#### Four\n\n##### Five\n\n###### Six\n\nWords.\n\n> Said.\n\n```\ncode\n```\n";

/// A new file says of every kind what a new document looks like here, and it comes back as no change.
#[test]
fn new_files_look_as_new_documents() {
    let document = files::read(ALL.as_bytes()).unwrap().0;
    for format in KINDS {
        let written = made(&document, format);
        let again = opened(&written.bytes, format);
        assert!(!told(&written));
        assert_eq!(words(&again.styles), "", "{format:?}");
        assert!(again.styles == Styles::default() && again.source.styles == again.styles);
        let empty = opened(&made(&Document { paragraphs: vec![Paragraph::default()], ..Document::default() }, format).bytes, format);
        assert_eq!(words(&empty.styles), "", "{format:?}, whose styles are none but the usual one");
    }
}

/// Whether a file of this format has no words for some of it.
fn unsaid(styles: &Styles, format: Format) -> bool {
    let (code, new) = (styles.of(CODE), Styles::default().of(CODE));
    if format == Format::Docx { (0..SORTS.len()).any(|sort| styles.of(sort).size % 10 > 0) } else { (code.above, code.below) != (new.above, new.below) }
}

/// The title of a list of contents goes on looking as a heading when the text that looked so does not any more (000-APP-0412).
#[test]
fn the_title_of_the_contents_stays_a_heading() {
    for format in KINDS {
        let mut document = files::read(b"---\nwrite: 2\nwrite-body: bold=yes\n---\n\n{.contents levels=2}\n`Contents`\n\n# One\n\nwords\n").unwrap().0;
        let title = |document: &Document| document.paragraphs.iter().find(|p| matches!(p.kind, Kind::Contents(_))).map(|p| (String::from(&p.rich.text), p.rich.runs[0].look.marks, p.own.bold)).unwrap();
        assert_eq!(title(&document), ("Contents".into(), crate::doc::CODE, None));
        document = opened(&made(&document, format).bytes, format);
        document.styles.all[BODY].bold = Some(false);
        let again = opened(&made(&document, format).bytes, format);
        assert_eq!((title(&again), again.styles.of(BODY).bold, again.styles.of(HEADING).bold), (("Contents".into(), crate::doc::CODE, None), false, true), "{format:?}");
    }
}

/// Whatever the kinds look like, a file has it: in a new one, and in one whose looks are changed after it was read.
#[test]
fn any_looks_are_kept() {
    let (mut exact, mut rounded, mut alike) = (0, 0, 0);
    let only: Option<u64> = std::env::var("MIND_SEED").ok().and_then(|seed| seed.parse().ok());
    for seed in (0..random::rounds(400)).filter(|seed| only.is_none_or(|only| only == *seed)) {
        for format in KINDS {
            let (mut document, styles) = (random::any(seed), random::looked(seed + 77));
            document.styles = styles;
            let written = made(&document, format);
            let mut again = opened(&written.bytes, format);
            // Letters are of half a point in one of them, and no style says what room is around a program's text in the other.
            assert_eq!(same(&again.styles, &styles), !told(&written), "seed {seed} {format:?}\n{}--- is\n{}--- was", words(&again.styles), words(&styles));
            if told(&written) { rounded += 1; assert!(unsaid(&styles, format), "seed {seed} {format:?}\n{}", words(&styles)); continue; }
            exact += 1;
            // The text of a file whose looks alone are changed stays.
            let left = made(&again, format);
            are_same(&part(&left.bytes, sheet(format)), &part(&written.bytes, sheet(format)), &format!("seed {seed} {format:?}"));
            let mut other = random::looked(seed + 991);
            if seed % 2 == 0 { other.numbers = again.styles.numbers; for (other, was) in other.all.iter_mut().zip(&styles.all) { (other.above, other.below, other.left, other.right, other.first, other.close) = (was.above, was.below, was.left, was.right, was.first, was.close); } }
            again.styles = other;
            let twice = made(&again, format);
            let last = opened(&twice.bytes, format);
            assert_eq!(same(&last.styles, &other), !told(&twice), "seed {seed} {format:?}\n{}--- is\n{}--- was", words(&last.styles), words(&other));
            assert!(twice.lost.is_none() || written.lost.is_some(), "seed {seed} {format:?}: {:?}", twice.lost);
            assert!(!told(&twice) || unsaid(&other, format), "seed {seed} {format:?}\n{}", words(&other));
            // Paragraphs of items, cells and notes stand where they do by themselves: they say so where their style would move them. So do words
            // that are not bold or slanted, whatever their kind is. Small capitals are taken from words whose kind is in capitals now.
            let small = again.paragraphs.iter().any(|p| other.manner(p).marks() & CAPITALS != 0 && p.rich.runs.iter().any(|run| run.look.marks & SMALL != 0));
            let places = |styles: &Styles| -> Vec<_> { (0..SORTS.len()).map(|sort| { let of = styles.of(sort); (of.above, of.below, of.left, of.right, of.first, of.close) }).collect() };
            if places(&other) == places(&styles) && other.numbers == again.source.styles.numbers && document.paragraphs.iter().all(|p| p.own.lacks() == 0) && !small { alike += 1; are_same(&part(&twice.bytes, text(format)), &part(&left.bytes, text(format)), &format!("seed {seed} {format:?}\n{}--- was\n{}", words(&other), words(&styles))); }
            // And as they were before, it says nothing else than it did.
            again.styles = again.source.styles;
            are_same(&part(&made(&again, format).bytes, sheet(format)), &part(&written.bytes, sheet(format)), &format!("seed {seed} {format:?}"));
        }
    }
    assert!(only.is_some() || exact > rounded && alike > exact / 4, "{exact}, {rounded} and {alike}");
}

#[test]
fn fonts_are_of_three_sorts() {
    let of = |name: &str| letters(name, "", false);
    for name in ["Times New Roman", "Liberation Serif", "Cambria", "Georgia", "Book Antiqua", "PT Serif", "Garamond"] { assert_eq!(of(name), Font::Serif, "{name}"); }
    for name in ["Calibri", "Arial", "Calibri Light", "Liberation Sans", "Verdana", "Segoe UI", "PT Sans", "MS Sans Serif", "Century Gothic", ""] { assert_eq!(of(name), Font::Sans, "{name}"); }
    for name in ["Courier New", "Consolas", "Liberation Mono", "PT Mono"] { assert_eq!(of(name), Font::Mono, "{name}"); }
    assert_eq!([letters("Own", "roman", false), letters("Own", "swiss", false), letters("Own", "swiss", true), letters("Own", "modern", false)], [Font::Serif, Font::Sans, Font::Mono, Font::Mono]);
}

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
/// A file as Word makes them: its fonts are its theme's, and its text is in a style of its own.
fn themed() -> Vec<u8> {
    let bytes = made(&files::read(b"a\n").unwrap().0, Format::Docx).bytes;
    let theme = "<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:themeElements><a:fontScheme name=\"Office\"><a:majorFont><a:latin typeface=\"Cambria\"/><a:ea typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>";
    let fonts = format!("<w:fonts {W}><w:font w:name=\"House\"><w:family w:val=\"roman\"/><w:pitch w:val=\"variable\"/></w:font><w:font w:name=\"Calibri\"><w:family w:val=\"swiss\"/></w:font></w:fonts>");
    let styles = format!("<w:styles {W}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:asciiTheme=\"minorHAnsi\" w:hAnsiTheme=\"minorHAnsi\" w:eastAsia=\"Yu Mincho\"/><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"200\" w:line=\"276\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"a\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"a\"/><w:next w:val=\"a\"/><w:pPr><w:keepNext/><w:spacing w:before=\"480\" w:after=\"0\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:rFonts w:asciiTheme=\"majorHAnsi\" w:hAnsiTheme=\"majorHAnsi\"/><w:b/><w:color w:val=\"365F91\" w:themeColor=\"accent1\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"Main\"><w:name w:val=\"Main text\"/><w:basedOn w:val=\"a\"/><w:pPr><w:ind w:firstLine=\"567\" w:firstLineChars=\"200\"/><w:jc w:val=\"both\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"House\" w:hAnsi=\"House\"/><w:sz w:val=\"24\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"Second\"><w:name w:val=\"Second text\"/><w:basedOn w:val=\"a\"/><w:pPr><w:ind w:firstLine=\"567\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"House\" w:hAnsi=\"House\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"Cells\"><w:name w:val=\"Cells\"/><w:basedOn w:val=\"Main\"/></w:style></w:styles>");
    let p = |style: &str, words: &str| format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr><w:r><w:t>{words}</w:t></w:r></w:p>");
    let document = part(&bytes, "word/document.xml");
    let body = [p("1", "Head"), p("Main", "Most of the words are here."), "<w:p><w:r><w:t>Few.</w:t></w:r></w:p>".into(), p("Second", "Some more."), format!("<w:tbl><w:tblGrid><w:gridCol w:w=\"4000\"/></w:tblGrid><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>", p("Cells", "A cell with more words than all the rest of the text has in it, which make no body.")), p("Main", "End.")].concat();
    let relations = part(&bytes, "word/_rels/document.xml.rels").replace("</Relationships>", "<Relationship Id=\"rIdT\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/><Relationship Id=\"rIdF\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable\" Target=\"fontTable.xml\"/></Relationships>");
    let types = part(&bytes, "[Content_Types].xml").replace("</Types>", "<Override PartName=\"/word/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/><Override PartName=\"/word/fontTable.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml\"/></Types>");
    with(&bytes, &[("[Content_Types].xml", &types), ("word/_rels/document.xml.rels", &relations), ("word/theme/theme1.xml", theme), ("word/fontTable.xml", &fonts), ("word/styles.xml", &styles), ("word/document.xml", &[&document[..document.find("<w:body>").unwrap() + 8], &body, &document[document.rfind("<w:sectPr").unwrap()..]].concat())])
}

#[test]
fn a_file_of_word_is_read_and_changed_where_it_says_it() {
    let bytes = themed();
    let mut document = opened(&bytes, Format::Docx);
    assert_eq!(document.source.named[..3], ["Main".to_string(), "Title".into(), "1".into()]);
    // 11 pt of the theme's sans, 10 pt after, 1.15 lines; the text is of 12 pt and set in, and has a font that only the file knows.
    let body = document.styles.of(BODY);
    assert_eq!((body.font, body.size, body.above, body.below, body.line, body.first, body.left), (Font::Serif, 240, 0, 200, Line::Part(115), 100, 0));
    let head = document.styles.of(HEADING);
    assert_eq!((head.font, head.size, head.bold, head.colour, head.above, head.below, head.first, head.line), (Font::Serif, 280, true, Some([0x36, 0x5f, 0x91]), 480, 0, 0, Line::Part(115)));
    assert_eq!(document.styles.all[HEADING].font, Some(Font::Serif), "another font than the text's, if one of the same sort");
    // As it is, it is the same file.
    let left = made(&document, Format::Docx);
    assert!(left.left.is_empty() && left.lost.is_none());
    are_same(&part(&left.bytes, "word/styles.xml"), &part(&bytes, "word/styles.xml"), "nobody changed it");
    // Other letters for the text: its style says it, and so do those of the rest of the text that had them, or it from the same.
    document.styles.takes("body", "font=sans size=10.5pt align=justify line=120% above=0pt below=6pt first=12.5mm").unwrap();
    let written = made(&document, Format::Docx);
    assert!(!told(&written) && written.lost.is_none());
    let (old, new) = (part(&bytes, "word/styles.xml"), part(&written.bytes, "word/styles.xml"));
    let of = |id: &str| style(&new, &format!("w:styleId=\"{id}\""), "</w:style>").to_string();
    assert_eq!(of("Main"), "<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"Main\"><w:name w:val=\"Main text\"/><w:basedOn w:val=\"a\"/><w:pPr><w:ind w:firstLine=\"709\"/><w:jc w:val=\"both\"/></w:pPr><w:rPr><w:rFonts w:asciiTheme=\"minorHAnsi\" w:hAnsiTheme=\"minorHAnsi\" w:cstheme=\"minorBidi\"/><w:sz w:val=\"21\"/><w:szCs w:val=\"21\"/></w:rPr></w:style>");
    assert!(of("a").ends_with("<w:qFormat/><w:pPr><w:spacing w:after=\"120\" w:line=\"288\" w:lineRule=\"auto\"/></w:pPr></w:style>"), "{}", of("a"));
    // The heading's font, size and room are its own.
    assert_eq!(of("1"), style(&old, "w:styleId=\"1\"", "</w:style>"));
    assert_eq!(part(&written.bytes, "word/document.xml"), part(&bytes, "word/document.xml"));
    let again = opened(&written.bytes, Format::Docx);
    assert!(same(&again.styles, &document.styles), "{}", words(&again.styles));
    assert!(of("Second").contains("w:asciiTheme=\"minorHAnsi\"") && !of("Second").contains("w:sz") && of("Second").contains("w:firstLine=\"709\""), "{}", of("Second"));
    // What stands in cells is of the text's letters, and set in as it was.
    assert!(of("Cells").contains("<w:pPr><w:spacing w:after=\"200\"/><w:ind w:firstLine=\"567\"/></w:pPr>") && !of("Cells").contains("w:rPr"), "{}", of("Cells"));
}

/// What is written anew in a file is of the styles its own text has.
#[test]
fn new_paragraphs_have_the_styles_of_the_text() {
    let mut document = opened(&themed(), Format::Docx);
    let new = files::read(b"New words.\n\n# New head\n").unwrap().0;
    let end = document.paragraphs.iter().position(|p| p.text() == "Some more.").unwrap() + 1;
    document.paragraphs.splice(end..end, new.paragraphs);
    let written = made(&document, Format::Docx);
    assert!(written.lost.is_none());
    let text = part(&written.bytes, "word/document.xml");
    for (style, words) in [("Main", "New words."), ("1", "New head")] { assert!(text.contains(&format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr><w:r><w:t>{words}<")), "{text}"); }
    assert!(same(&opened(&written.bytes, Format::Docx).styles, &document.styles));
}

/// A paragraph of which its file says nothing has the usual style, whatever style most of the text has: changed, moved to another
/// paper or gone on with, it says nothing still.
#[test]
fn bare_paragraphs_stay_bare() {
    let main = "<w:p><w:pPr><w:pStyle w:val=\"Main\"/></w:pPr><w:r><w:t>So many words of the text that its style is the one of most.</w:t></w:r></w:p>";
    let ends = "<w:p><w:pPr><w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/></w:sectPr></w:pPr></w:p>";
    let bytes = with(&themed(), &[("word/document.xml", &format!("<w:document {W}><w:body>{main}<w:p><w:r><w:t>Bare words.</w:t></w:r></w:p><w:p/>{ends}{main}</w:body></w:document>"))]);
    let mut document = opened(&bytes, Format::Docx);
    assert_eq!(document.source.named[BODY], "Main");
    // What is typed looks as the words before it.
    let bare = document.paragraphs[1].rich.runs[0].look;
    for (nth, paragraph) in document.paragraphs.iter_mut().enumerate() { paragraph.rich.push("!", if nth == 1 { bare } else { Look::default() }); paragraph.origin = None; }
    let mut next = document.paragraphs[1].clone();
    next.rich = Rich::default();
    next.rich.push("After them.", bare);
    document.paragraphs.insert(2, next);
    document.paragraphs.push(Paragraph { rich: Rich::plain("New ones."), ..Paragraph::default() });
    let written = made(&document, Format::Docx);
    let text = part(&written.bytes, "word/document.xml");
    assert!(written.lost.is_none());
    for has in ["<w:p><w:r><w:t>Bare words.!<", "<w:p><w:r><w:t>After them.<", "<w:p><w:r><w:rPr><w:rFonts w:ascii=\"House\" w:hAnsi=\"House\" w:cs=\"House\"/><w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/></w:rPr><w:t>!<", "<w:p><w:pPr><w:sectPr>", "<w:p><w:pPr><w:pStyle w:val=\"Main\"/></w:pPr><w:r><w:t>New ones.<"] { assert!(text.contains(has), "{has}\n{text}"); }
}

/// Files that say less than Word does: no style is said to be the usual one, there is none at all, or the text names one in vain.
#[test]
fn files_with_few_styles_take_other_looks() {
    let bytes = made(&files::read(b"Some words.\n\nMore.\n").unwrap().0, Format::Docx).bytes;
    let (styles, document) = (part(&bytes, "word/styles.xml"), part(&bytes, "word/document.xml"));
    let usual = style(&styles, "w:default=\"1\"", "</w:style>");
    let titled = document.replacen("<w:p>", "<w:p><w:pPr><w:pStyle w:val=\"Title\"/></w:pPr>", 1);
    assert!(titled != document);
    for (sheet, text) in [(styles.replace(" w:default=\"1\"", ""), &document), (styles.replace(usual, ""), &document), (format!("<w:styles {W}></w:styles>"), &document), (format!("<w:styles {W}></w:styles>"), &titled)] {
        let mut document = opened(&with(&bytes, &[("word/styles.xml", &sheet), ("word/document.xml", text)]), Format::Docx);
        assert!(document.paragraphs.iter().all(|p| p.kind == Kind::Body));
        let old = document.source.text.clone();
        document.styles.takes("body", "font=sans size=14pt line=100% above=3pt below=9pt").unwrap();
        document.styles.takes("title", "color=#102030").unwrap();
        let written = made(&document, Format::Docx);
        let again = opened(&written.bytes, Format::Docx);
        assert!(written.lost.is_none() && !told(&written) && same(&again.styles, &document.styles), "{sheet}\n{}", words(&again.styles));
        assert_eq!(again.source.text, old, "{sheet}");
    }
}

/// The files LibreOffice made: their looks are read as they are, and other ones are written into their own styles.
#[test]
fn files_of_libreoffice_change_in_their_styles() {
    let mut apart = 0;
    for (format, name) in KINDS.into_iter().zip(["docx", "odt"]) {
        let bytes = std::fs::read(format!("tests/data/write/libreoffice.{name}")).unwrap();
        let document = opened(&bytes, format);
        assert_eq!(words(&document.styles), if format == Format::Odt { SAMPLE.replace(" below=0pt line", " line") } else { SAMPLE.into() }, "{name}");
        for seed in 0..random::rounds(200) {
            let mut other = document.clone();
            // Some of the kinds as they are in the file, others not.
            let looked = random::looked(seed);
            for sort in looked.changed() { other.styles.all[sort] = looked.all[sort]; }
            let written = made(&other, format);
            let again = opened(&written.bytes, format);
            assert_eq!(same(&again.styles, &other.styles), !told(&written), "seed {seed} {name}\n{}--- is\n{}--- was", words(&again.styles), words(&other.styles));
            assert!(written.lost.is_none() && (!told(&written) || unsaid(&other.styles, format)), "seed {seed} {name} {:?}\n{}--- is\n{}", written.left, words(&other.styles), words(&again.styles));
            // Lists that a kind would bring together, and two styles of one kind, say themselves how close they stand.
            let close = |document: &Document| -> Vec<bool> { (0..SORTS.len()).map(|sort| document.styles.of(sort).close).collect() };
            if close(&other) != close(&document) { apart += 1; continue; }
            are_same(&part(&written.bytes, text(format)), &part(&bytes, text(format)), &format!("seed {seed} {name}"));
        }
    }
    assert!(apart < random::rounds(200), "{apart}");
}
const SAMPLE: &str = "body: size=12pt below=7pt line=115%
title: font=sans bold=yes align=center above=12pt below=6pt line=100%
heading-1: font=sans above=12pt line=100%
heading-2: font=sans size=16pt above=12pt below=6pt line=100%
heading-3: font=sans size=14pt below=6pt line=100%
heading-4: font=sans size=13pt above=12pt below=6pt line=100%
heading-5: font=sans above=12pt below=6pt line=100%
heading-6: font=sans above=12pt below=6pt line=100%
quote: below=14.15pt line=100% left=5.1mm right=10mm
code: size=10pt below=0pt line=100%
caption: size=12pt above=6pt below=6pt line=100%
";

/// MIND_FILES: a list of files by other programs. Each gets other looks, by its place in the list; MIND_TO: where those are written.
#[test]
#[ignore]
fn files_change_in_their_styles_too() {
    let (mut all, mut good, mut texts, mut rounded) = (0, 0, 0, 0);
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let format = if path.ends_with(".docx") { Format::Docx } else { Format::Odt };
        let Ok(bytes) = std::fs::read(path) else { continue };
        let read = std::panic::catch_unwind(|| if format == Format::Odt { odt::read(&bytes) } else { docx::read(&bytes) });
        let Ok(Ok(mut document)) = read else { continue };
        document.source.package = bytes.clone();
        all += 1;
        if std::env::var("MIND_SHOW").is_ok() { println!("{path}\n  styles {:?}\n{}", document.source.named, words(&document.styles)); }
        let done = std::panic::catch_unwind(|| {
            let write = |document: &Document| if format == Format::Odt { odt::write(document, None, NONE, NOWHERE) } else { docx::write(document, None, NONE, NOWHERE) };
            let left = match write(&document) { Ok(left) => left, Err(why) => return Err(why.to_string()) };
            if told(&left) { return Err("its own looks are not as they were read".into()); }
            let mut other = document.clone();
            let looked = random::looked(nth as u64);
            for sort in looked.changed() { other.styles.all[sort] = looked.all[sort]; }
            let written = write(&other).map_err(String::from)?;
            let again = if format == Format::Odt { odt::read(&written.bytes) } else { docx::read(&written.bytes) }.map_err(String::from)?;
            if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{nth:04}.{}", if format == Format::Odt { "odt" } else { "docx" }), &written.bytes).unwrap(); }
            if again.source.named != document.source.named { return Err(format!("the styles of its kinds were {:?} and are {:?}", document.source.named, again.source.named)); }
            if written.lost.is_some() && left.lost.is_none() { return Err("a paragraph of it is not as it was".into()); }
            if !same(&again.styles, &other.styles) && !(told(&written) && unsaid(&other.styles, format)) { return Err(format!("told {}\n{}--- is\n{}--- was", told(&written), words(&again.styles), words(&other.styles))); }
            if std::env::var("MIND_TEXTS").is_ok() && again.source.text != document.source.text { let (a, b) = (&document.source.text, &again.source.text); let at = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count(); let cut = |text: &str| String::from_utf8_lossy(&text.as_bytes()[at.saturating_sub(200)..(at + 200).min(text.len())]).into_owned(); println!("{path}: TEXT\n was {}\n is  {}", cut(a), cut(b)); }
            Ok((told(&written), again.source.text == document.source.text))
        }).unwrap_or(Err("PANIC".into()));
        match done { Ok((told, same)) => { good += 1; rounded += usize::from(told); texts += usize::from(same); } Err(why) => println!("{path}: {why}") }
    }
    println!("{good} of {all} have other looks, {rounded} of them not all; the text of {texts} is as it was");
}

/// MIND_FILE, MIND_TO: a text or a file that is written as a file of the format its new name has.
#[test]
#[ignore]
fn turned() {
    let (from, to) = (std::env::var("MIND_FILE").unwrap(), std::env::var("MIND_TO").unwrap());
    let of = |path: &str| if path.ends_with(".odt") { Format::Odt } else { Format::Docx };
    let bytes = std::fs::read(&from).unwrap();
    let document = if from.ends_with(".md") { files::read(&bytes).unwrap().0 } else { opened(&bytes, of(&from)) };
    let written = made(&document, of(&to));
    println!("left {:?} lost {:?}\n{}", written.left, written.lost, words(&opened(&written.bytes, of(&to)).styles));
    std::fs::write(to, written.bytes).unwrap();
}
