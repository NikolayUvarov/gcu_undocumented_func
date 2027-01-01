//! The paper of a document (258-APP-0354), for tests/write_screen_host.rs: what files say of it, its dialog, and what is made of
//! it in every kind of file.
use super::*;
use crate::deflate::Archive;
use crate::package::Files;
use crate::paper::{numbers, Paper, NAMED};

const LETTER_SIZED: Paper = Paper { wide: 2159, high: 2794, margins: [254; 4], ends: crate::paper::ENDS };

#[test]
fn a_paper_is_said_in_words() {
    for (_, wide, high) in NAMED { for (wide, high) in [(wide, high), (high, wide)] {
        let paper = Paper { wide, high, margins: [100, 205, 300, 254], ends: crate::paper::ENDS };
        let said = paper.said();
        let (size, margins) = said.strip_prefix("paper=").unwrap().split_once(" margins=").unwrap();
        assert_eq!((Paper::sized(size), Paper::margined(margins)), (Some((wide, high)), Some(paper.margins)), "{said}");
        assert_eq!(paper.name().unwrap().1, wide > high);
    } }
    assert_eq!(Paper::default().told(), "A4, 210 × 297 mm, margins 20, 20, 20, 25 mm");
    assert_eq!(Paper { wide: 3000, high: 2005, margins: [0; 4], ends: crate::paper::ENDS }.said(), "paper=300x200.5 margins=0");
    assert_eq!(LETTER_SIZED.said(), "paper=Letter margins=25.4");
    for (text, wanted) in [("210 x 297", Some(vec![2100, 2970])), ("210x297", Some(vec![2100, 2970])), (" 210mm × 297mm ", Some(vec![2100, 2970])), ("20,20,20,25", Some(vec![200, 200, 200, 250])), ("20, 20, 20, 25.4", Some(vec![200, 200, 200, 254])), ("20 20 20 25,4", Some(vec![200, 200, 200, 254])), ("25.46", Some(vec![254])), ("", None), ("a4", None), ("-1", None), ("1..2", None), ("99999", None), (".5", None), ("20 cm", None)] { assert_eq!(numbers(text), wanted, "{text}"); }
    // What a file means by a few twentieths of a point more or less.
    let of = |wide: f32, high: f32| Paper::of(wide / 1440.0, high / 1440.0, [1.0; 4]).and_then(|paper| paper.name());
    assert_eq!([of(11906.0, 16838.0), of(11907.0, 16840.0), of(11900.0, 16832.0), of(12240.0, 15840.0), of(16838.0, 11906.0), of(11500.0, 16838.0)], [Some(("A4", false)), Some(("A4", false)), Some(("A4", false)), Some(("Letter", false)), Some(("A4", true)), None]);
    // No room for a text, and what is no length.
    for (wide, high, margins) in [(1.9, 10.0, [0.5; 4]), (8.0, 0.9, [0.0; 4]), (f32::NAN, 10.0, [0.0; 4]), (8.0, 10.0, [f32::INFINITY, 0.0, 0.0, 0.0]), (-8.0, 10.0, [0.0; 4]), (70.0, 10.0, [0.0; 4])] { assert_eq!(Paper::of(wide, high, margins), None); }
    for (wide, high, margins) in [(u16::MAX, u16::MAX, [u16::MAX; 4]), (0, 0, [0; 4]), (500, 500, [200, 200, 200, u16::MAX])] { assert_eq!(Paper { wide, high, margins, ends: crate::paper::ENDS }.sound(), None); }
}

#[test]
fn markdown_says_it_in_its_first_line() {
    let of = |text: &str| { let (document, _) = files::read(text.as_bytes()).unwrap(); let said = writing::write(&document).text; assert_eq!(said, text); document };
    assert_eq!(of("---\nwrite: 2 paper=Letter margins=25.4\n---\n\na\n").paper, LETTER_SIZED);
    assert_eq!(of("---\nwrite: 2 recording paper=A5-landscape margins=10,11,12,13.5\n---\n\na\n").paper, Paper { wide: 2100, high: 1480, margins: [100, 110, 120, 135], ends: crate::paper::ENDS });
    // Not as it is written here, it stays so while nobody changes it; and what it does not say is as usual.
    assert_eq!(of("---\nwrite: 2 margins=10 paper=a4-landscape\nauthor: A\n---\n*  a\n").paper, Paper { wide: 2970, high: 2100, margins: [100; 4], ends: crate::paper::ENDS });
    assert_eq!(of("---\nwrite: 2 paper=100x100mm\n---\n*  a\n").paper, Paper { wide: 1000, high: 1000, ..Paper::default() });
    assert_eq!(of("a\n").paper, Paper::default());
    // What is not understood makes a text of another edition, whose first lines stay.
    for odd in ["paper=", "paper=Quarto", "paper=20x20", "margins=1,2", "margins=200", "paper", "paper=A4 other"] { let text = format!("---\nwrite: 2 {odd}\n---\n\na\n"); assert_eq!(of(&text).paper, Paper::default(), "{odd}"); }
    // Another paper changes that line and nothing else.
    let mut document = of("---\nwrite: 2\nauthor: A\n---\n\n*  a\n");
    document.paper = LETTER_SIZED;
    assert_eq!(writing::write(&document).text, "---\nwrite: 2 paper=Letter margins=25.4\nauthor: A\n---\n\n*  a\n");
    let mut document = of("*  a\n");
    document.paper = LETTER_SIZED;
    assert!(settled::own(&document));
    assert_eq!(writing::write(&document).text, "---\nwrite: 2 paper=Letter margins=25.4\n---\n\n*  a\n");
    let mut document = of("---\nwrite: 2 paper=Letter margins=25.4\n---\n\n*  a\n");
    document.paper = Paper::default();
    assert_eq!(writing::write(&document).text, "---\nwrite: 2\n---\n\n*  a\n");
}

/// Fills in the dialog: how often Right is pressed at the size, whether its side is another one, and what is typed.
fn turned(s: &mut Screen, right: usize, side: bool, size: Option<&str>, margins: Option<&str>) -> Outcome {
    menu(s, "View", "The paper");
    assert!(s.status().contains("DIALOG=FORM"), "{}", s.status());
    let types = |s: &mut Screen, text: Option<&str>| if let Some(text) = text { for _ in 0..40 { press(s, KEY_BACKSPACE); } typed(s, text); };
    for _ in 0..right { press(s, KEY_RIGHT); }
    press(s, KEY_DOWN);
    if side { typed(s, " "); }
    press(s, KEY_DOWN);
    types(s, size);
    press(s, KEY_DOWN);
    types(s, margins);
    press(s, KEY_ENTER)
}

#[test]
fn a_dialog_changes_it_and_a_step_takes_it_back() {
    let mut s = open("one\n\ntwo\n");
    assert!(!s.status().contains("PAPER="));
    turned(&mut s, 0, false, None, None);
    assert!(!s.editor.modified() && s.dialog.is_none(), "{}", s.status());
    // A5, then on its side too, then a size of its own.
    turned(&mut s, 1, false, None, Some("10, 15, 20, 25"));
    assert!(s.status().contains(" PAPER=148x210 MARGINS=10,15,20,25 ") && s.status().ends_with("SAID=The paper: A5, 148 × 210 mm, margins 10, 15, 20, 25 mm") && s.status().contains("UNDO=1/0 CHANGED"), "{}", s.status());
    turned(&mut s, 0, true, None, None);
    assert_eq!(s.editor.document.paper, Paper { wide: 2100, high: 1480, margins: [100, 150, 200, 250], ends: crate::paper::ENDS });
    turned(&mut s, 0, false, Some("333.3x200"), Some("5"));
    assert_eq!(s.editor.document.paper, Paper { wide: 3333, high: 2000, margins: [50; 4], ends: crate::paper::ENDS });
    turned(&mut s, 0, true, None, None);
    assert_eq!(s.editor.document.paper, Paper { wide: 2000, high: 3333, margins: [50; 4], ends: crate::paper::ENDS });
    turned(&mut s, 0, false, None, Some(" 15,5"));
    assert_eq!(s.editor.document.paper.margins, [155; 4]);
    s.editor.undo(false);
    // What cannot be is said, and nothing is changed.
    for (size, margins, why) in [(Some("A4"), None, "a size is two numbers"), (Some("100 100 100"), None, "a size is two numbers"), (None, Some("1, 2"), "margins are four numbers"), (None, Some("95"), "25.4 mm of text"), (Some("5000 x 100"), None, "no side over 1200 mm")] {
        turned(&mut s, 0, false, size, margins);
        assert!(s.status().contains("DIALOG=FORM") && draw(&mut s, 100, 40).0.join("\n").contains(why), "{size:?} {margins:?}\n{}", draw(&mut s, 100, 40).0.join("\n"));
        press(&mut s, KEY_ESC);
        assert_eq!(s.editor.document.paper.high, 3333);
    }
    let four = |s: &mut Screen| { for _ in 0..4 { assert!(s.editor.undo(false)); } };
    four(&mut s);
    assert!(s.editor.document.paper == Paper::default() && !s.editor.modified() && !s.editor.undo(false));
    for _ in 0..4 { assert!(s.editor.undo(true)); }
    assert_eq!(s.editor.document.paper, Paper { wide: 2000, high: 3333, margins: [50; 4], ends: crate::paper::ENDS });
    // Its place says it, and the Markdown file has it.
    menu(&mut s, "View", "About");
    assert!(draw(&mut s, 100, 40).0.join("\n").contains("Paper: 200 × 333.3 mm, margins 5, 5, 5, 5 mm"));
    press(&mut s, KEY_ESC);
    assert!(matches!(press(&mut s, f(4)), Outcome::Save { .. }));
    assert_eq!(std::str::from_utf8(s.bytes()).unwrap(), "---\nwrite: 2 paper=200x333.3 margins=5\n---\n\none\n\ntwo\n");
    let bytes = s.bytes().len();
    s.saved(Ok(bytes));
    assert!(s.status().contains("with write's own signs"), "{}", s.status());
    // What was not saved comes back with it.
    typed(&mut s, "x");
    let (again, _) = packed::unpack(&packed::pack(&s.editor.document, s.editor.cursor())).unwrap();
    assert_eq!(again.paper, s.editor.document.paper);
    let mut other = open("one\n\ntwo\n");
    other.editor.restore(again, Place::default());
    assert_eq!((other.editor.document.paper, other.editor.steps()), (s.editor.document.paper, (1, 0)));
    assert!(other.editor.undo(false) && other.editor.document.paper == Paper::default());
}

/// What was refused is typed again in the same dialog.
#[test]
fn a_refused_margin_is_typed_again() {
    let mut s = open("one\n");
    turned(&mut s, 1, true, None, Some("70"));
    assert!(s.status().contains("DIALOG=FORM"), "{}", s.status());
    for _ in 0..40 { press(&mut s, KEY_BACKSPACE); }
    typed(&mut s, "15,5");
    press(&mut s, KEY_ENTER);
    assert!(s.status().ends_with(" PAPER=210x148 MARGINS=15.5,15.5,15.5,15.5 FILE=ram:a.md SAID=The paper: A5 on its side, 210 × 148 mm, margins 15.5, 15.5, 15.5, 15.5 mm"), "{}\n{}", s.status(), draw(&mut s, 100, 40).0.join("\n"));
}

/// A file with some of its parts.
fn package(parts: &[(&str, &str)]) -> Vec<u8> { let mut archive = Archive::new(None); for (name, text) in parts { archive.file(name, true); archive.write(text.as_bytes()); } archive.finish() }
/// A `.docx` file with this in its body.
pub fn docx(body: &str) -> Vec<u8> { docx_with(body, &[], false) }
/// With heads and feet, `header1`, `footer2` and so on, each led to by its name; `even`: pages of even numbers have their own.
pub fn docx_with(body: &str, parts: &[(&str, &str)], even: bool) -> Vec<u8> {
    let kind = |name: &str| if name.starts_with("header") { "header" } else { "footer" };
    let about = |name: &str, text: String| if parts.is_empty() && !even { None } else { Some((String::from(name), text)) };
    let to = |id: &str, kind: &str| format!("<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"{id}.xml\"/>");
    let own: Vec<(String, String)> = [about("word/_rels/document.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{}{}</Relationships>", to("settings", "settings"), parts.iter().map(|(name, _)| to(name, kind(name))).collect::<String>())),
        about("word/settings.xml", format!("<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">{}</w:settings>", if even { "<w:evenAndOddHeaders/>" } else { "" }))].into_iter().flatten()
        .chain(parts.iter().map(|(name, inside)| { let root = if kind(name) == "header" { "hdr" } else { "ftr" }; (format!("word/{name}.xml"), format!("<w:{root} xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">{inside}</w:{root}>")) })).collect();
    let text = format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}</w:body></w:document>");
    let mut all = vec![("[Content_Types].xml", "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>"),
        ("_rels/.rels", "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>"),
        ("word/document.xml", &text)];
    all.extend(own.iter().map(|(name, text)| (name.as_str(), text.as_str())));
    package(&all)
}
/// The text of the part that a saved file has.
fn part(bytes: &[u8], name: &str) -> String { String::from_utf8(Files::open(bytes, 64 << 20, "").unwrap().read(name).unwrap().unwrap()).unwrap() }
pub fn saves(s: &mut Screen) -> Vec<u8> { assert!(matches!(press(s, f(4)), Outcome::Save { .. }), "{}", s.status()); s.bytes().to_vec() }

const WIDE: &str = "<w:sectPr w:rsidR=\"00A1\"><w:type w:val=\"nextPage\"/><w:pgSz w:w=\"16838\" w:h=\"11906\" w:orient=\"landscape\" w:code=\"9\"/><w:pgMar w:top=\"720\" w:right=\"720\" w:bottom=\"720\" w:left=\"720\" w:header=\"100\" w:footer=\"200\" w:gutter=\"0\"/><w:cols w:num=\"2\" w:space=\"708\"/></w:sectPr>";
const USUAL: &str = "<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"-1440\" w:right=\"1800\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"360\"/><w:cols w:space=\"720\"/><w:docGrid w:linePitch=\"360\"/></w:sectPr>";

#[test]
fn sections_of_a_docx_file_have_papers() {
    let line = |text: &str| format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");
    let end = |text: &str, section: &str| format!("<w:p><w:pPr>{section}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>");
    // Three sections: one paragraph on its side, two and one on the paper of a letter, each on a page of its own.
    let body = [end("one", WIDE), line("two"), end("three", USUAL), line("four"), USUAL.into()].concat();
    let mut s = Screen::new(Document::default());
    opens(&mut s, &docx(&body), "ram:a.docx");
    let usual = Paper { wide: 2159, high: 2794, margins: [254, 318, 254, 318], ends: [127; 2] };
    let side = Paper { wide: 2970, high: 2100, margins: [127; 4], ends: [18, 35] };
    assert_eq!((s.editor.document.paper, s.editor.document.source.paper), (side, side));
    assert_eq!(crate::sheets::papers(&s.editor.document), [(0, side), (1, usual)]);
    assert_eq!(s.editor.document.paragraphs.iter().map(|p| p.page.on()).collect::<Vec<_>>(), [false, true, false, true]);
    // Nothing changed is nothing changed.
    typed(&mut s, "x");
    let text = part(&saves(&mut s), "word/document.xml");
    assert!(text.contains(WIDE) && text.matches(USUAL).count() == 2, "{text}");
    press(&mut s, KEY_BACKSPACE);
    // Another right margin: both sections of that part get it, and say all else as before.
    press(&mut s, KEY_DOWN);
    turned(&mut s, 0, false, None, Some("25.4, 20, 25.4, 31.8"));
    let text = part(&saves(&mut s), "word/document.xml");
    let now = USUAL.replace("w:right=\"1800\"", "w:right=\"1134\"");
    assert!(text.contains(WIDE) && text.matches(&now).count() == 2 && text.contains(&line("four")), "{text}");
    // Another left one has the gutter in it; the size of a sheet on its side says so.
    turned(&mut s, 0, true, None, Some("30, 20, 25.4, 20"));
    let bytes = saves(&mut s);
    let text = part(&bytes, "word/document.xml");
    let now = "<w:sectPr><w:pgSz w:w=\"15840\" w:h=\"12240\" w:orient=\"landscape\"/><w:pgMar w:top=\"1701\" w:right=\"1134\" w:bottom=\"1440\" w:left=\"1134\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/><w:cols w:space=\"720\"/><w:docGrid w:linePitch=\"360\"/></w:sectPr>";
    assert!(text.contains(WIDE) && text.matches(now).count() == 2, "{text}");
    let again = files::read_named(&bytes, files::Named::of("a.docx")).unwrap().0;
    assert_eq!(crate::sheets::papers(&again), [(0, side), (1, Paper { wide: 2794, high: 2159, margins: [300, 200, 254, 200], ends: [127; 2] })]);
    // Taken back, the file is as it was.
    while s.editor.undo(false) {}
    assert_eq!(part(&saves(&mut s), "word/document.xml"), part(&docx(&body), "word/document.xml"));

    // The paper of the first part; the other stays.
    let body = [line("a"), line("b"), end("one", WIDE), line("two"), USUAL.into()].concat();
    opens(&mut s, &docx(&body), "ram:a.docx");
    assert_eq!(s.editor.document.paper, side);
    turned(&mut s, 1, false, None, None);
    let text = part(&saves(&mut s), "word/document.xml");
    assert!(text.contains(USUAL) && text.contains("<w:type w:val=\"nextPage\"/><w:pgSz w:w=\"11906\" w:h=\"8391\" w:orient=\"landscape\"/><w:pgMar w:top=\"720\" w:right=\"720\"") && text.contains("w:header=\"100\" w:footer=\"200\" w:gutter=\"0\"/><w:cols w:num=\"2\""), "{text}");
    assert!(text.contains("<w:sectPr w:rsidR=\"00A1\">"));
}

#[test]
fn a_docx_file_may_say_little_of_its_paper() {
    let mut s = Screen::new(Document::default());
    let plain = Paper { wide: 2159, high: 2794, margins: [254; 4], ends: crate::paper::ENDS };
    let line = "<w:p><w:r><w:t>a</w:t></w:r></w:p>";
    let own = "<w:pgSz w:w=\"12240\" w:h=\"20160\"/><w:pgMar w:top=\"567\" w:right=\"567\" w:bottom=\"567\" w:left=\"567\" w:gutter=\"0\" w:header=\"709\" w:footer=\"709\"/>";
    for (section, was) in [("", plain), ("<w:sectPr/>", plain), ("<w:sectPr></w:sectPr>", plain), ("<w:sectPr><w:cols w:space=\"1\"/></w:sectPr>", plain),
        // One that a text has no room on is as a new one's; lengths with units are those of strict files.
        ("<w:sectPr><w:pgSz w:w=\"100\" w:h=\"100\"/></w:sectPr>", Paper::default()), ("<w:sectPr><w:pgSz w:w=\"x\"/><w:pgMar w:top=\"\"/></w:sectPr>", plain),
        ("<w:sectPr><w:pgSz w:w=\"210mm\" w:h=\"29.7cm\"/><w:pgMar w:top=\"1in\" w:right=\"72pt\" w:bottom=\"6pc\" w:left=\"25.4mm\"/></w:sectPr>", Paper { margins: [254; 4], ..Paper::default() })] {
        opens(&mut s, &docx(&[line, section].concat()), "ram:a.docx");
        assert_eq!(s.editor.document.paper, was, "{section}");
        typed(&mut s, "x");
        let text = part(&saves(&mut s), "word/document.xml");
        assert!(text.contains(&format!("</w:p>{section}</w:body>")), "{section}: {text}");
        let at = |name: &str| NAMED.iter().position(|named| named.0 == name).unwrap();
        turned(&mut s, at("Legal") - at(was.name().unwrap().0), false, None, Some("10"));
        let bytes = saves(&mut s);
        let text = part(&bytes, "word/document.xml");
        let tail = &text[text.find("</w:p>").unwrap()..];
        assert!(tail.contains("w:w=\"12240\" w:h=\"20160\"") && tail.contains("w:top=\"567\"") && tail.contains("w:left=\"567\"") && tail.matches("<w:sectPr").count() == 1, "{section}: {text}");
        if section.is_empty() { assert!(tail.contains(own), "{text}"); }
        assert_eq!(files::read_named(&bytes, files::Named::of("a.docx")).unwrap().0.paper, Paper { wide: 2159, high: 3556, margins: [100; 4], ends: crate::paper::ENDS }, "{section}");
    }
}

/// An `.odt` file: the layouts and kinds of pages, the styles of its own, and its text.
fn odt(layouts: &str, masters: &str, own: &str, text: &str) -> Vec<u8> {
    let names = ["office", "style", "text", "table"].map(|name| format!(" xmlns:{name}=\"urn:oasis:names:tc:opendocument:xmlns:{name}:1.0\"")).concat() + " xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" office:version=\"1.3\"";
    package(&[("mimetype", odt::DOCUMENT), ("content.xml", &format!("<office:document-content{names}><office:automatic-styles>{own}</office:automatic-styles><office:body><office:text>{text}</office:text></office:body></office:document-content>")),
        ("styles.xml", &format!("<office:document-styles{names}><office:styles><style:style style:name=\"Standard\" style:family=\"paragraph\"/><style:style style:name=\"Front\" style:family=\"paragraph\" style:master-page-name=\"First\"/></office:styles><office:automatic-styles>{layouts}</office:automatic-styles><office:master-styles>{masters}</office:master-styles></office:document-styles>")),
        ("META-INF/manifest.xml", "<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>")])
}
fn layout(name: &str, says: &str, rest: &str) -> String { format!("<style:page-layout style:name=\"{name}\"><style:page-layout-properties {says}/>{rest}</style:page-layout>") }
fn master(name: &str, layout: &str, more: &str, inside: &str) -> String { format!("<style:master-page style:name=\"{name}\" style:page-layout-name=\"{layout}\"{more}>{inside}</style:master-page>") }

#[test]
fn layouts_of_an_odt_file_have_papers() {
    let mut s = Screen::new(Document::default());
    let size = "fo:page-width=\"21.001cm\" fo:page-height=\"29.7cm\" style:num-format=\"1\" style:print-orientation=\"portrait\"";
    let sides = "fo:margin-top=\"2cm\" fo:margin-bottom=\"2cm\" fo:margin-left=\"2cm\" fo:margin-right=\"2cm\"";
    let wide = "fo:page-width=\"297mm\" fo:page-height=\"210mm\" style:print-orientation=\"landscape\" fo:margin-top=\"1cm\" fo:margin-bottom=\"1cm\" fo:margin-left=\"1cm\" fo:margin-right=\"1cm\"";
    let ends = "<style:footnote-sep style:width=\"0.018cm\"/>";
    let layouts = [layout("pm1", &format!("{size} {sides} style:writing-mode=\"lr-tb\""), ends), layout("pm2", &format!("{size} {sides}"), ""), layout("pm3", wide, "")].concat();
    let masters = [master("Standard", "pm1", "", ""), master("First", "pm2", " style:next-style-name=\"Standard\"", ""), master("Side", "pm3", "", "")].concat();
    let usual = Paper { margins: [200; 4], ..Paper::default() };
    let side = "<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:master-page-name=\"Side\"/>";
    let text = |style: &str| format!("<text:sequence-decls/><text:p text:style-name=\"{style}\">a</text:p><text:p text:style-name=\"Standard\">b</text:p>");
    for (style, was) in [("Standard", usual), ("Front", usual), ("None", usual), ("P1", Paper { wide: 2970, high: 2100, margins: [100; 4], ends: crate::paper::ENDS })] {
        opens(&mut s, &odt(&layouts, &masters, side, &text(style)), "ram:a.odt");
        assert_eq!(s.editor.document.paper, was, "{style}");
    }
    // Nothing changed is nothing changed.
    let file = odt(&layouts, &masters, side, &text("Front"));
    opens(&mut s, &file, "ram:a.odt");
    let bytes = saves(&mut s);
    assert!(["content.xml", "styles.xml"].iter().all(|name| part(&bytes, name) == part(&file, name)));
    // Another left margin is that of both layouts with this paper; all else they say stays, and so does the third one.
    turned(&mut s, 0, false, None, Some("20, 20, 20, 30"));
    let bytes = saves(&mut s);
    let named = part(&bytes, "styles.xml");
    let sides = sides.replace("fo:margin-left=\"2cm\"", "fo:margin-left=\"30mm\"");
    assert!(named.contains(&[layout("pm1", &format!("{size} {sides} style:writing-mode=\"lr-tb\""), ends), layout("pm2", &format!("{size} {sides}"), ""), layout("pm3", wide, "")].concat()), "{named}");
    assert_eq!(part(&bytes, "content.xml"), part(&file, "content.xml"));
    assert_eq!(files::read_named(&bytes, files::Named::of("a.odt")).unwrap().0.paper, Paper { margins: [200, 200, 200, 300], ..usual });
    turned(&mut s, 0, true, None, None);
    let named = part(&saves(&mut s), "styles.xml");
    assert!(named.matches("fo:page-width=\"297mm\" fo:page-height=\"210mm\" style:num-format=\"1\" style:print-orientation=\"landscape\"").count() == 2, "{named}");
    while s.editor.undo(false) {}
    assert_eq!(part(&saves(&mut s), "styles.xml"), part(&file, "styles.xml"));
}

#[test]
fn a_header_of_an_odt_file_takes_room() {
    let mut s = Screen::new(Document::default());
    let sides = "fo:page-width=\"210mm\" fo:page-height=\"297mm\" fo:margin-top=\"1cm\" fo:margin-bottom=\"1cm\" fo:margin-left=\"2cm\" fo:margin-right=\"2cm\"";
    let end = |which: &str, says: &str| format!("<style:{which}-style><style:header-footer-properties {says}/></style:{which}-style>");
    let ends = [end("header", "fo:min-height=\"0cm\" fo:margin-bottom=\"5mm\""), end("footer", "svg:height=\"30mm\" fo:margin-top=\"5mm\"")].concat();
    let lines = |which: &str, count: usize| format!("<style:{which}>{}</style:{which}>", "<text:p>h</text:p>".repeat(count));
    let text = "<text:p>a</text:p>";
    // A line and what is between, or the height that is said; what no page of this kind has takes nothing.
    for (inside, room) in [(String::new(), [0, 0]), (lines("header", 1), [99, 0]), (lines("header", 2), [148, 0]), (lines("footer", 1), [0, 300]), (lines("header", 1).replace("<style:header>", "<style:header style:display=\"false\">"), [0, 0]), ([lines("header", 1), lines("header-left", 5), lines("footer", 1)].concat(), [99, 300])] {
        opens(&mut s, &odt(&layout("pm1", sides, &ends), &master("Standard", "pm1", "", &inside), "", text), "ram:a.odt");
        assert_eq!(s.editor.document.paper.margins, [100 + room[0], 200, 100 + room[1], 200], "{inside}");
        // Where the text begins is where it was told to, header or not.
        turned(&mut s, 0, false, None, Some("50, 20, 60, 20"));
        let bytes = saves(&mut s);
        let named = part(&bytes, "styles.xml");
        // What is there stays as far from the edge, and has all of the room up to the text.
        let foot = if room[1] > 0 { files::read_named(&bytes, files::Named::of("a.odt")).unwrap().0.paper.ends[1] } else { 600 };
        let [top, bottom] = [if room[0] > 0 { 100 } else { 500 }, foot].map(crate::paper::millimetres);
        assert!(named.contains(&format!("fo:margin-top=\"{top}mm\" fo:margin-bottom=\"{bottom}mm\"")), "{named}");
        assert_eq!((named.contains("<style:header-footer-properties fo:min-height=\"40mm\""), named.contains(&format!("fo:min-height=\"{}mm\"", crate::paper::millimetres(600 - foot)))), (room[0] > 0, room[1] > 0), "{named}");
        assert_eq!(files::read_named(&bytes, files::Named::of("a.odt")).unwrap().0.paper.margins, [500, 200, 600, 200]);
    }
    // Where the margin has no room for the footer the text ends above it, there as on the pages here.
    turned(&mut s, 0, false, None, Some("50, 20, 10, 20"));
    let end = s.editor.document.paper.ends[1];
    let paper = files::read_named(&saves(&mut s), files::Named::of("a.odt")).unwrap().0.paper;
    // Its line, and what the file has between it and the text.
    assert_eq!((paper.margins, paper.ends[1]), ([500, 200, end + 49 + 50, 200], end));
    // One word for all sides; and layouts that say nothing, or are not there.
    opens(&mut s, &odt(&layout("pm1", "fo:page-width=\"210mm\" fo:page-height=\"297mm\" fo:margin=\"3cm\" fo:margin-left=\"1cm\"", ""), &master("Standard", "pm1", "", ""), "", text), "ram:a.odt");
    assert_eq!(s.editor.document.paper.margins, [300, 300, 300, 100]);
    turned(&mut s, 0, false, None, Some("30, 30, 40, 10"));
    assert!(part(&saves(&mut s), "styles.xml").contains("fo:margin-left=\"1cm\" style:print-orientation=\"portrait\" fo:margin-top=\"3cm\" fo:margin-right=\"3cm\" fo:margin-bottom=\"40mm\""), "{}", part(s.bytes(), "styles.xml"));
    assert_eq!(files::read_named(s.bytes(), files::Named::of("a.odt")).unwrap().0.paper.margins, [300, 300, 400, 100]);
    for (layouts, masters, has) in [(String::new(), String::new(), false), (layout("pm1", "", ""), master("Standard", "pm1", "", ""), true), (layout("pm1", sides, ""), master("Standard", "pm9", "", ""), false), (layout("pm1", sides, ""), [master("Standard", "pm1", " style:next-style-name=\"B\"", ""), master("B", "pm1", " style:next-style-name=\"C\"", ""), master("C", "pm1", " style:next-style-name=\"Standard\"", "")].concat(), true)] {
        opens(&mut s, &odt(&layouts, &masters, "", text), "ram:a.odt");
        turned(&mut s, 1, false, None, None);
        let paper = s.editor.document.paper;
        if has { assert_eq!(files::read_named(&saves(&mut s), files::Named::of("a.odt")).unwrap().0.paper, paper); continue; }
        press(&mut s, f(4));
        assert!(s.status().contains("DIALOG=LEFT") && draw(&mut s, 100, 40).0.join("\n").contains("the size of its paper and the margins"), "{}", s.status());
        press(&mut s, KEY_ESC);
    }
    // Two kinds of pages laid out alike, of which only the one that is used has a header.
    let masters = [master("Standard", "pm1", "", ""), master("First", "pm1", "", &lines("header", 1))].concat();
    opens(&mut s, &odt(&layout("pm1", sides, &ends), &masters, "", "<text:p text:style-name=\"Front\">a</text:p>"), "ram:a.odt");
    assert_eq!(s.editor.document.paper.margins, [199, 200, 100, 200]);
    turned(&mut s, 0, false, None, Some("30"));
    assert_eq!(files::read_named(&saves(&mut s), files::Named::of("a.odt")).unwrap().0.paper.margins, [300; 4]);
}

#[test]
fn every_kind_of_file_has_it() {
    let mut s = open("one\n\n![a](p.png){width=50%}\n\ntwo\n");
    turned(&mut s, 5, true, None, Some("10, 20, 30, 40"));
    let paper = Paper { wide: 2794, high: 2159, margins: [100, 200, 300, 400], ends: crate::paper::ENDS };
    assert_eq!(s.editor.document.paper, paper);
    // As a new file of each kind, and as a page that is opened again.
    for name in ["ram:b.odt", "ram:b.docx", "ram:b.md"] {
        named(&mut s, name);
        assert!(!s.bytes().is_empty(), "{name}: {}", s.status());
        let again = files::read_named(s.bytes(), files::Named::of(name)).unwrap().0;
        assert_eq!((again.paper, again.source.paper), (paper, paper), "{name}");
        press(&mut s, KEY_ESC);
    }
    let page = hypertext::page(&s.editor.document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
    assert!(page.contains("<style>@page{size:279.4mm 215.9mm;margin:10mm 20mm 30mm 40mm}body{"), "{page}");
    assert_eq!(web::read(&page).unwrap().paper, paper);
    assert_eq!(web::read(&hypertext::page(&Document::default(), "@page{size:1mm 1mm;margin:0", &|from| from.into(), &|_| None, hypertext::BARE).text).unwrap().paper, Paper::default());
    // The usual paper is not said, and what a page written elsewhere says is its own matter.
    assert!(!hypertext::page(&open("a\n").editor.document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text.contains("@page"));
    assert_eq!(web::read(&page.replace("MIND Core", "Other")).unwrap().paper, Paper::default());
}

/// The paper read of a file without what an .odt file says otherwise: no margin is smaller there than what stands in it, and nothing
/// says how far from the edge a head stands that is not there.
fn meant(read: Paper, paper: Paper, format: Format, document: &Document) -> Paper {
    let (mut read, ends) = (read, ends::Ends::new(document));
    for (nth, end) in paper.ends.into_iter().enumerate().filter(|_| format == Format::Odt) {
        let there = ends::ENDS.iter().any(|one| usize::from(one.foot) == nth && ends.get(*one).is_some());
        if !there { read.ends[nth] = end; } else if paper.margins[2 * nth] <= end && read.margins[2 * nth] >= end { read.margins[2 * nth] = paper.margins[2 * nth]; }
    }
    read
}

/// Any document on any paper comes back on it from every kind of file.
#[test]
fn any_paper_goes_through_every_file() {
    for seed in 0..random::rounds(150) {
        let paper = random::sheet(seed);
        let mut document = random::any(seed);
        document.paper = paper;
        // One that begins on paper of its own has no page on the document's.
        if document.paragraphs[0].page.sheet().is_some() { document.paragraphs[0].page = Opens::default(); }
        let text = writing::write(&document).text;
        assert_eq!(blocks::read(&text).unwrap().paper, paper, "seed {seed}: {}", text.lines().take(12).collect::<Vec<_>>().join("\n"));
        for format in [Format::Odt, Format::Docx] {
            let written = files::written(&document, format, None, &|_, _| None, NOWHERE).unwrap();
            let again = files::read_named(&written.bytes, files::Named::of(files::end(format))).unwrap().0;
            assert_eq!(meant(again.paper, paper, format, &document), paper, "seed {seed} {format:?}");
            // And from there on another one.
            let mut again = again;
            again.source.package = written.bytes.as_slice().into();
            let next = random::sheet(seed + 1000);
            let mut editor = editing::Editor::new(again);
            editor.papered(next, crate::sheets::For::All).unwrap();
            let written = files::written(&editor.document, format, None, &|_, _| None, NOWHERE).unwrap();
            let last = files::read_named(&written.bytes, files::Named::of(files::end(format))).unwrap().0;
            assert_eq!(meant(last.paper, next, format, &editor.document), next, "seed {seed} {format:?} from {paper:?}");
            let fitted = crate::office::fitted(&editor.document, format);
            let mut wanted = fitted.wanted();
            for (&id, &stands) in &fitted.stands { if let Some(Thing::Image { width, site, pose, .. }) = wanted.things.get_mut(id as usize - 1) { (*width, *site, *pose) = stands; } }
            if let Some(at) = random::unnamed(random::unboxed(wanted)).differs(&random::unnamed(random::unboxed(last.clone()))) { panic!("seed {seed} {format:?} at {at}, {:?} {:?}: {} / {}", written.lost, written.left, random::said(&editor.document, at), random::said(&last, at)); }
        }
        assert_eq!(web::read(&hypertext::page(&document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text).unwrap().paper, paper, "seed {seed}");
    }
}

/// The papers of files (development aid): MIND_FILES, a list of them.
#[test]
#[ignore]
fn files_have() {
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        let Ok((document, _)) = files::read_named(&std::fs::read(path).unwrap(), files::Named::of(path)) else { println!("{path}\t-"); continue };
        println!("{path}\t{}", document.paper.said());
    }
}

/// Files put on another paper (development aid): MIND_FILES, a list of them; MIND_TO, where the new ones go.
#[test]
#[ignore]
fn files_are_turned() {
    let (mut all, mut good, now) = (0, 0, Paper { wide: 2000, high: 2600, margins: [310, 320, 330, 340], ends: crate::paper::ENDS });
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        let named = files::Named::of(path);
        let bytes = std::fs::read(path).unwrap();
        let Ok((mut document, _)) = files::read_named(&bytes, named) else { continue };
        all += 1;
        document.recording = false;
        document.source.package = bytes.as_slice().into();
        let (was, format) = (document.paper, document.source.format);
        let mut editor = editing::Editor::new(document);
        editor.papered(now, crate::sheets::For::All).unwrap();
        let written = match files::written(&editor.document, format, None, &|_, _| None, NOWHERE) { Ok(written) => written, Err(why) => { println!("{path}: {why}"); continue } };
        let last = files::read_named(&written.bytes, named).unwrap().0;
        let mut wanted = crate::office::fitted(&editor.document, format).wanted();
        for thing in &mut wanted.things { if let Thing::Image { width, site, pose, .. } = thing { (*width, *site, *pose) = Default::default(); } }
        let mut found = last.clone();
        for thing in &mut found.things { if let Thing::Image { width, site, pose, .. } = thing { (*width, *site, *pose) = Default::default(); } }
        let told: Vec<&str> = written.left.iter().map(|(what, _)| what.as_str()).collect();
        if last.paper == now && written.lost.is_none() && told.is_empty() && wanted.differs(&found).is_none() { good += 1; } else { println!("{path}: {} for {}, lost {:?}, told {told:?}, differs {:?}", last.paper.said(), was.said(), written.lost, wanted.differs(&found).map(|at| (at, random::said(&wanted, at), random::said(&found, at)))); }
        if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{all:04}_{}", path.rsplit('/').next().unwrap()), &written.bytes).unwrap(); }
    }
    println!("{good} of {all} on the other paper with all they had");
}
