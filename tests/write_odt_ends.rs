//! Heads and feet of pages in `.odt` files (258-APP-0364): what is read of them, how they are changed, made and taken off, which
//! kinds of pages have which, and the room they take, for tests/write_odt_host.rs.
use super::*;
use crate::ends::{End, Ends, Stands, ENDS};
use crate::paper::Paper;

const HEAD: End = ENDS[0];
const FOOT: End = ENDS[1];
const FIRST: End = ENDS[2];
const PAGE: &str = "<text:page-number text:select-page=\"current\">7</text:page-number>";
const PAGES: &str = "<text:page-count>9</text:page-count>";

fn words(words: &str) -> String { format!("<text:p text:style-name=\"Header\">{words}</text:p>") }
/// The part of styles.xml that says how pages are: `more`: styles beside the layout; `room`: what the layout says of heads and feet.
fn styles(more: &str, room: &str, masters: &str, version: &str) -> String {
    let empty = part(&made(&Document { paragraphs: vec![Paragraph::default()], ..Document::default() }), "styles.xml").replacen("office:version=\"1.3\"", &format!("office:version=\"{version}\""), 1);
    let layout = |name: &str, usage: &str| format!("<style:page-layout style:name=\"{name}\"{usage}><style:page-layout-properties fo:page-width=\"21cm\" fo:page-height=\"29.7cm\" fo:margin=\"2cm\" style:num-format=\"1\"/>{room}</style:page-layout>");
    let begins = empty.find("<office:automatic-styles>").unwrap();
    [&empty[..begins], "<office:automatic-styles>", &layout("L", ""), &layout("Even", " style:page-usage=\"left\""), more, "</office:automatic-styles><office:master-styles>", masters, "</office:master-styles></office:document-styles>"].concat()
}
/// A file with such heads and feet; `own`: styles that the text has.
fn file(own: &str, body: &str, styles: &str) -> Vec<u8> {
    let empty = made(&Document { paragraphs: vec![Paragraph::default()], ..Document::default() });
    let text = part(&empty, "content.xml");
    let at = text.find("<office:text>").unwrap() + 13;
    let text = [&text[..at], body, "</office:text></office:body></office:document-content>"].concat().replace("<office:automatic-styles/>", &format!("<office:automatic-styles>{own}</office:automatic-styles>"));
    with(&empty, &[("content.xml", &text), ("styles.xml", styles)])
}
fn made(document: &Document) -> Vec<u8> { odt::write(document, None, NONE, NOWHERE).unwrap().bytes }
fn master(name: &str, more: &str, heads: &str) -> String { format!("<style:master-page style:name=\"{name}\" style:page-layout-name=\"L\"{more}>{heads}</style:master-page>") }
const ROOM: &str = "<style:header-style><style:header-footer-properties fo:min-height=\"0cm\" fo:margin-left=\"0cm\" fo:margin-bottom=\"0.5cm\"/></style:header-style><style:footer-style><style:header-footer-properties fo:min-height=\"0cm\" fo:margin-top=\"0.5cm\"/></style:footer-style>";
fn plain(heads: &str) -> Vec<u8> { file("", "<text:p>Text</text:p>", &styles("", ROOM, &master("Standard", "", heads), "1.3")) }

/// The words of each head and foot, those that are there.
fn told(document: &Document) -> Vec<String> {
    let ends = Ends::new(document);
    ENDS.iter().filter_map(|&end| Some(format!("{}: {}", end.name(), document.paragraphs[ends.get(end)?].iter().map(|p| p.rich.spans().map(|(range, look)| match document.get(look.object) { Some(Thing::Count(Count::Page)) => "#", Some(Thing::Count(Count::Pages)) => "##", _ => &p.rich.text[range] }.to_string()).collect::<String>()).collect::<Vec<_>>().join("|")))).collect()
}
/// What is in the file after a change, which loses nothing; the document read of it says the same.
fn after(document: &Document) -> (Vec<u8>, Document) {
    let written = odt::write(document, None, NONE, NOWHERE).unwrap();
    assert!(written.lost.is_none(), "{:?}\n{}", written.left, heads(&written.bytes));
    let again = opened(&written.bytes).unwrap();
    // And again, left as it is.
    let more = odt::write(&again, None, NONE, NOWHERE).unwrap();
    assert!(more.lost.is_none() && more.left.is_empty(), "{:?}", more.left);
    assert_eq!(others(&more.bytes, &written.bytes), [] as [&str; 0]);
    (written.bytes, again)
}
fn heads(bytes: &[u8]) -> String { let text = part(bytes, "styles.xml"); text[text.find("<office:automatic-styles").unwrap()..].into() }
fn typed(editor: &mut Editor, words: &str) { for c in words.chars() { editor.typed(c).unwrap(); } }
fn put(document: &mut Document, end: End, words: &str) {
    let at = Ends::new(document).get(end).unwrap().start;
    let look = document.paragraphs[at].rich.look(0);
    let mut new = Rich::default();
    new.push(words, Look { object: 0, ..look });
    let p = &mut document.paragraphs[at];
    p.rich.replace(0..0, &new);
    p.origin = None;
}
fn others(a: &[u8], b: &[u8]) -> Vec<String> { ["content.xml", "styles.xml", "settings.xml"].iter().filter(|name| part(a, name) != part(b, name)).map(|name| name.to_string()).collect() }

const LETTERS: &str = "<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Header\"><style:paragraph-properties fo:text-align=\"end\"/></style:style><style:style style:name=\"T1\" style:family=\"text\"><style:text-properties fo:font-weight=\"bold\"/></style:style>";
const OTHERS: &str = "<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Standard\"><style:paragraph-properties fo:text-align=\"center\"/></style:style><style:style style:name=\"T1\" style:family=\"text\"><style:text-properties fo:font-style=\"italic\"/></style:style><text:list-style style:name=\"L1\"><text:list-level-style-number text:level=\"1\" style:num-suffix=\".\" style:num-format=\"1\"/></text:list-style><style:style style:name=\"T\" style:family=\"table\"><style:table-properties style:width=\"8cm\" table:align=\"left\"/></style:style><style:style style:name=\"T.A\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"8cm\"/></style:style><style:style style:name=\"T.A1\" style:family=\"table-cell\"><style:table-cell-properties fo:padding=\"1mm\"/></style:style>";
/// One name is of two styles: that of the text, and that of the heads.
fn twice() -> Vec<u8> {
    let head = format!("<style:header><text:p text:style-name=\"P1\">Head <text:span text:style-name=\"T1\">bold</text:span></text:p></style:header><style:footer><text:p text:style-name=\"Footer\">{PAGE} of {PAGES}</text:p></style:footer>");
    file(OTHERS, "<text:p text:style-name=\"P1\">Text <text:span text:style-name=\"T1\">slanted</text:span></text:p><text:list text:style-name=\"L1\"><text:list-item><text:p>one</text:p></text:list-item></text:list><table:table table:name=\"T\" table:style-name=\"T\"><table:table-column table:style-name=\"T.A\"/><table:table-row><table:table-cell table:style-name=\"T.A1\"><text:p>cell</text:p></table:table-cell></table:table-row></table:table><text:p/>", &styles(LETTERS, ROOM, &master("Standard", "", &head), "1.3"))
}

#[test]
fn they_are_read() {
    let bytes = twice();
    let document = opened(&bytes).unwrap();
    assert_eq!(told(&document), ["page-head: Head bold", "page-foot: # of ##"]);
    let lines = all(&document.clone().loosened(false));
    assert!(lines[0].starts_with("Body Centre ") && lines[0].ends_with("\"Text \" | \"slanted\" 2"), "{}", lines[0]);
    assert!(lines[4].starts_with("Body Right ") && lines[4].ends_with("[page-head] \"Head \" | \"bold\" 1"), "{}", lines[4]);
    assert!(lines[5].ends_with("[page-foot] \"\u{fffc}\" Count(Page) | \" of \" | \"\u{fffc}\" Count(Pages)"), "{}", lines[5]);
    assert!(document.source.dressed && document.source.beside.is_empty());
    // Those of the first page and of even ones, by both names they go under.
    for (version, first) in [("1.3", "style:header-first"), ("1.2", "loext:header-first xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\"")] {
        let end = first.split(' ').next().unwrap();
        let bytes = file("", "<text:p>Text</text:p>", &styles("", ROOM, &master("Standard", "", &format!("<style:header>{}{}</style:header><style:header-left><text:p/></style:header-left><{first}>{}</{end}><style:footer>{}</style:footer>", words("Of all"), words("Two"), words("Of the first"), words("Foot"))), version));
        let mut document = opened(&bytes).unwrap();
        assert_eq!(told(&document), ["page-head: Of all|Two", "page-foot: Foot", "first-page-head: Of the first", "even-page-head: "], "{version}");
        assert!(document.source.beside.is_empty());
        put(&mut document, FIRST, "New: ");
        let (now, again) = after(&document);
        assert_eq!(told(&again)[2], "first-page-head: New: Of the first");
        assert_eq!(others(&now, &bytes), ["styles.xml"]);
        assert!(heads(&now).contains(&format!("<{first}>")));
    }
    // One of the first page is seen only beside that of all, one that is not to be shown is, and one without a paragraph is none.
    assert_eq!(told(&opened(&plain(&format!("<style:header-first>{}</style:header-first>", words("a")))).unwrap()), [] as [&str; 0]);
    assert_eq!(told(&opened(&plain(&format!("<style:header/><style:footer style:display=\"false\">{}</style:footer>", words("a")))).unwrap()), [] as [&str; 0]);
    // Nobody changed anything: every byte stays.
    let same = odt::write(&document, None, NONE, NOWHERE).unwrap();
    assert!(same.lost.is_none() && same.left.is_empty());
    assert_eq!(others(&same.bytes, &bytes), [] as [&str; 0]);
}

#[test]
fn a_change_stays_in_its_part() {
    let bytes = twice();
    let mut document = opened(&bytes).unwrap();
    put(&mut document, HEAD, "New ");
    let (now, again) = after(&document);
    assert_eq!(told(&again), ["page-head: New Head bold", "page-foot: # of ##"]);
    assert_eq!(others(&now, &bytes), ["styles.xml"]);
    assert_eq!(part(&now, "styles.xml").replace("New Head", "Head"), part(&bytes, "styles.xml"));
    // A change in the text leaves them.
    let mut document = opened(&bytes).unwrap();
    document.paragraphs[0].rich.push("!", Look::default());
    document.paragraphs[0].origin = None;
    assert_eq!(others(&after(&document).0, &bytes), ["content.xml"]);
}

/// What goes from the text into a head, and the other way, takes its looks along: the styles there are others by the same names.
#[test]
fn what_is_moved_keeps_its_look() {
    let bytes = twice();
    let document = opened(&bytes).unwrap();
    let look = |document: &Document, nth: usize| { let line = all(&document.clone().loosened(false))[nth].clone(); line };
    let moved = |from: usize, to: usize| {
        let mut document = document.clone();
        let p = document.paragraphs[from].clone();
        document.paragraphs[to] = Paragraph { within: document.paragraphs[to].within.clone(), origin: None, ..p };
        after(&document)
    };
    let (now, again) = moved(0, 4);
    assert_eq!(look(&again, 4).replace("[page-head]", "[]"), look(&document, 0));
    assert!(!heads(&now).contains('\u{FDD0}') && !part(&now, "content.xml").contains('\u{FDD0}'));
    assert_eq!(others(&now, &bytes), ["styles.xml"]);
    let (now, again) = moved(4, 0);
    assert_eq!(look(&again, 0).replace("[]", "[page-head]"), look(&document, 4));
    assert_eq!(others(&now, &bytes), ["content.xml"]);
    // A list and a table in a head.
    let mut document = document.clone();
    let mut inner: Vec<Paragraph> = document.paragraphs[1..3].to_vec();
    for p in &mut inner { p.within.insert(0, Frame::End(HEAD)); p.origin = None; }
    document.paragraphs.splice(4..4, inner);
    let (now, again) = after(&document);
    assert_eq!(told(&again)[0], "page-head: one|cell|Head bold");
    let heads = heads(&now);
    for name in ["WL1", "WTable1", "WColumn1", "WCell1"] { assert!(heads.contains(&format!("style:name=\"{name}\"")) && heads.matches(&format!("\"{name}\"")).count() == 2, "{name} {heads}"); }
    assert_eq!(others(&now, &bytes), ["styles.xml"]);
}

#[test]
fn new_ones_get_a_place() {
    // A new document, a file of another program that has none, and one whose layout has room for them.
    let others: [Option<Vec<u8>>; 3] = [None, Some(file("", "<text:p>Text</text:p>", &styles("", "", "<style:master-page style:name=\"Standard\" style:page-layout-name=\"L\"/>", "1.2"))), Some(plain(""))];
    for (nth, bytes) in others.iter().enumerate() {
        let mut editor = Editor::new(bytes.as_ref().map_or_else(|| Document { paragraphs: vec![Paragraph::default()], ..Document::default() }, |bytes| opened(bytes).unwrap()));
        editor.head(None, false).unwrap();
        typed(&mut editor, "The head");
        editor.head(None, true).unwrap();
        let (now, again) = after(&editor.document);
        assert_eq!(told(&again), ["page-head: The head", "page-foot: #"]);
        // The text stays where it was: they stand in the margins.
        assert_eq!((again.paper, again.source.apart), (editor.document.paper, [0; 2]), "{nth} {}", heads(&now));
        assert!(heads(&now).contains("fo:margin-top=\"12.5mm\"") && heads(&now).contains("fo:min-height=\"7.5mm\" fo:margin-bottom=\"6.5mm\" style:dynamic-spacing=\"true\"") || nth == 2, "{}", heads(&now));
        // With those of the first page and of even ones.
        editor.heads([true, true], Paper { ends: [50, 70], ..editor.document.paper }).unwrap();
        let (now, again) = after(&editor.document);
        assert_eq!(told(&again), ["page-head: The head", "page-foot: #", "first-page-head: ", "first-page-foot: ", "even-page-head: The head", "even-page-foot: #"]);
        assert_eq!(again.paper, editor.document.paper);
        let text = heads(&now);
        let order = ["<style:header>", "<style:header-left>", "header-first", "<style:footer>", "<style:footer-left>", "footer-first"].map(|name| text.find(name).unwrap());
        assert!(order.is_sorted(), "{text}");
        assert_eq!(text.contains("<loext:header-first xmlns:loext="), nth == 1, "{text}");
        // And without them again, in that file.
        let mut editor = Editor::new(again);
        editor.heads([false, false], editor.document.paper).unwrap();
        let (now, again) = after(&editor.document);
        assert_eq!(told(&again), ["page-head: The head", "page-foot: #"]);
        assert_eq!(heads(&now).matches("The head").count(), 1);
        // Without any the margins are those of the text.
        let mut document = again;
        document.paragraphs.retain(|p| ends::of(p).is_none());
        let (now, again) = after(&document);
        assert!(told(&again).is_empty() && !heads(&now).contains("The head"));
        assert_eq!(again.paper.margins, document.paper.margins);
    }
}

#[test]
fn what_is_taken_off_is_not_in_the_file() {
    let mut document = opened(&plain(&format!("<style:header>{}</style:header><style:header-first>{}</style:header-first><style:footer>{}</style:footer>", words("A secret"), words("Another secret"), words("Foot")))).unwrap();
    document.paragraphs.retain(|p| !matches!(ends::of(p), Some(End { foot: false, .. })));
    let (now, again) = after(&document);
    assert_eq!(told(&again), ["page-foot: Foot"]);
    assert!(!heads(&now).contains("secret") && !heads(&now).contains("<style:header>") && !heads(&now).contains("header-first"), "{}", heads(&now));
}

/// LibreOffice shows none of the first page or of even ones where all pages have none, and no foot of a first page that has only
/// a head of its own.
#[test]
fn a_file_gets_what_libreoffice_needs() {
    let mut editor = Editor::new(Document { paragraphs: vec![Paragraph::default()], ..Document::default() });
    editor.head(None, true).unwrap();
    let mut document = editor.document;
    let mut rich = Rich::default();
    rich.push("First", Look::default());
    document.paragraphs.push(Paragraph { within: vec![Frame::End(FIRST)], rich, ..Paragraph::default() });
    let (now, again) = after(&document);
    assert_eq!(told(&again), ["page-head: ", "page-foot: #", "first-page-head: First", "first-page-foot: #"], "{}", heads(&now));
    // A file that has it otherwise is left so.
    let bytes = plain(&format!("<style:header>{}</style:header><style:header-first>{}</style:header-first><style:footer>{}</style:footer>", words("All"), words("First"), words("Foot")));
    let mut document = opened(&bytes).unwrap();
    put(&mut document, HEAD, "New ");
    let (now, again) = after(&document);
    assert_eq!(told(&again), ["page-head: New All", "page-foot: Foot", "first-page-head: First"]);
    assert!(!heads(&now).contains("footer-first"));
}

#[test]
fn kinds_of_pages_have_their_own() {
    let begins = "<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:master-page-name=\"First\"/>";
    let text = "<text:p text:style-name=\"P1\">Title</text:p><text:p>Text</text:p>";
    let head = |name: &str| format!("<style:header>{}</style:header>", words(name));
    // The first page is another one.
    let masters = [master("First", " style:next-style-name=\"Standard\"", &head("Of the first")), master("Standard", "", &(head("Of all") + &format!("<style:footer>{}</style:footer>", words(PAGE)))), master("Index", "", &head("Never there"))].concat();
    let bytes = file(begins, text, &styles("", ROOM, &masters, "1.3"));
    let document = opened(&bytes).unwrap();
    assert_eq!(told(&document), ["page-head: Of all", "page-foot: #", "first-page-head: Of the first", "first-page-foot: "]);
    assert!(document.source.beside.is_empty(), "{:?}", document.source.beside);
    let edit = |change: &dyn Fn(&mut Document)| { let mut document = document.clone(); change(&mut document); after(&document) };
    let (now, again) = edit(&|document| put(document, FIRST, "New: "));
    assert_eq!(told(&again), ["page-head: Of all", "page-foot: #", "first-page-head: New: Of the first", "first-page-foot: "]);
    assert_eq!(part(&now, "styles.xml").replace("New: ", ""), part(&bytes, "styles.xml"));
    // Without one of its own the first page has that of all.
    let (now, again) = edit(&|document| document.paragraphs.retain(|p| !matches!(ends::of(p), Some(End { on: ends::On::First, .. }))));
    assert_eq!(told(&again), ["page-head: Of all", "page-foot: #", "first-page-head: Of all", "first-page-foot: #"], "{}", heads(&now));
    // A text that begins with another paragraph begins with another page.
    let (_, again) = edit(&|document| { document.paragraphs.remove(0); });
    assert_eq!(told(&again), ["page-head: Of all", "page-foot: #", "first-page-head: Of the first", "first-page-foot: "]);
    // Left and right ones take turns.
    let turns = [master("Standard", " style:next-style-name=\"Left\"", &head("Right")), format!("<style:master-page style:name=\"Left\" style:page-layout-name=\"Even\" style:next-style-name=\"Standard\">{}</style:master-page>", head("Left"))].concat();
    let mut document = opened(&file("", "<text:p>Text</text:p>", &styles("", ROOM, &turns, "1.3"))).unwrap();
    assert_eq!(told(&document), ["page-head: Right", "even-page-head: Left"]);
    put(&mut document, ENDS[4], "New ");
    assert_eq!(told(&after(&document).1), ["page-head: Right", "even-page-head: New Left"]);
    // Pages of other kinds in the text are told of.
    let bytes = file(&begins.replace("First", "Index"), &(String::from("<text:p>Text</text:p>") + text), &styles("", ROOM, &masters, "1.3"));
    let document = opened(&bytes).unwrap();
    assert_eq!((told(&document), document.source.beside), (vec!["page-head: Of all".to_string(), "page-foot: #".into()], vec![("heads and feet of other kinds of pages".to_string(), 1)]));
}

/// The room of heads and feet, as LibreOffice 24.2 takes it (knowledge/58): the text of these files begins, and the last line of
/// their feet ends, where it has them. One that grows into what is between it and the text says where that begins unless it is
/// higher, which the pages see to.
#[test]
fn they_take_room() {
    let room = |head: &str, foot: &str| format!("<style:header-style><style:header-footer-properties {head}/></style:header-style><style:footer-style><style:header-footer-properties {foot}/></style:footer-style>");
    let style = "<style:style style:name=\"P1\" style:family=\"paragraph\"><style:text-properties fo:font-size=\"12pt\"/></style:style>";
    let document = |lines: usize, room: &str| { let line = "<text:p text:style-name=\"P1\">H</text:p>".repeat(lines); opened(&file("", "<text:p>Text</text:p>", &styles(style, room, &master("Standard", "", &format!("<style:header>{line}</style:header><style:footer>{line}</style:footer>")), "1.3"))).unwrap() };
    let (mm, of) = (|n: u32| format!("{n}mm"), |a: &str, b: &str, c: &str| (format!("{a} fo:margin-bottom=\"{b}\"{c}"), format!("{a} fo:margin-top=\"{b}\"{c}")));
    let min = |n: u32| format!("fo:min-height=\"{}\"", mm(n));
    let grows = " style:dynamic-spacing=\"true\"";
    // The lines, what the layout says, and where the text begins, the foot ends, and how far they are apart at the least.
    for (lines, (head, foot), top, low, apart) in [
        (1, of(&min(20), "5mm", ""), 400, 301, 50), (1, of(&min(0), "5mm", ""), 299, 200, 50), (5, of(&min(10), "5mm", ""), 495, 200, 50), (1, of("svg:height=\"20mm\"", "5mm", ""), 400, 301, 0), (5, of("svg:height=\"20mm\"", "5mm", ""), 400, 200, 0),
        (1, of(&min(20), "19mm", grows), 400, 200, 0), (5, of(&min(20), "19mm", grows), 400, 200, 0), (1, of(&min(0), "0mm", grows), 249, 200, 0), (1, of(&min(20), "5mm", grows), 400, 301, 0),
    ] {
        let read = document(lines, &room(&head, &foot));
        assert_eq!((read.paper.margins[0], read.paper.margins[2], read.paper.ends, read.source.apart), (top, top, [200, low], [apart; 2]), "{lines} {head}");
    }
    // Without a word of the layout a head is as high as its words.
    assert_eq!(document(1, "").paper.margins, [249, 200, 249, 200]);
    // One that is higher than the sheet leaves the paper what it is.
    assert_eq!((document(80, "").paper.margins, document(80, "").paper.high), ([200; 4], 2970));
    // Sizes of words, room between paragraphs, tables and pictures count.
    let high = |inside: &str| opened(&file("", "<text:p>Text</text:p>", &styles(&(style.to_string() + "<style:style style:name=\"P2\" style:family=\"paragraph\"><style:paragraph-properties fo:margin-top=\"2mm\" fo:margin-bottom=\"3mm\" fo:line-height=\"100%\"/><style:text-properties fo:font-size=\"24pt\"/></style:style><style:style style:name=\"T1\" style:family=\"text\"><style:text-properties fo:font-size=\"24pt\"/></style:style>"), "", &master("Standard", "", &format!("<style:header>{inside}</style:header>")), "1.3"))).unwrap().paper.margins[0] - 200;
    assert_eq!(high("<text:p text:style-name=\"P1\">a<text:span text:style-name=\"T1\">b</text:span></text:p>"), 98);
    assert_eq!(high("<text:p text:style-name=\"P2\">a</text:p><text:p text:style-name=\"P2\">b</text:p>"), 20 + 98 + 30 + 98);
    assert_eq!(high("<text:p text:style-name=\"P1\">a<text:line-break/>b</text:p>"), 98);
    assert_eq!(high("<table:table><table:table-column table:number-columns-repeated=\"2\"/><table:table-row><table:table-cell><text:p text:style-name=\"P1\">a</text:p></table:table-cell><table:table-cell><text:p text:style-name=\"P1\">b</text:p><text:p text:style-name=\"P1\">c</text:p></table:table-cell></table:table-row></table:table>"), 98);
    assert_eq!(high("<text:p text:style-name=\"P1\"><draw:frame text:anchor-type=\"as-char\" svg:width=\"4cm\" svg:height=\"3cm\"><draw:image/></draw:frame></text:p>"), 300);
}

/// Another paper moves what stands on it, and what the layout says beside stays.
#[test]
fn another_paper_has_them_too() {
    let bytes = plain(&format!("<style:header>{}</style:header><style:footer>{}</style:footer>", words("Head"), words("Foot")));
    let read = opened(&bytes).unwrap();
    let change = |paper: Paper| { let (now, again) = { let mut document = read.clone(); document.paper = paper; after(&document) }; (part(&now, "styles.xml"), again) };
    // Wider margins at the sides: the rooms of heads stay as they were.
    let (text, again) = change(Paper { margins: [read.paper.margins[0], 300, read.paper.margins[2], 300], ..read.paper });
    assert_eq!((again.paper.margins[1], again.paper.margins[0], again.source.apart), (300, read.paper.margins[0], [50; 2]));
    assert!(text.contains(ROOM), "{text}");
    // A text that begins lower, with heads nearer to the edge.
    let paper = Paper { margins: [400, 200, 350, 200], ends: [100, 150], ..read.paper };
    let (text, again) = change(paper);
    assert_eq!(again.paper, paper, "{text}");
    // On a sheet lying.
    let paper = Paper { wide: 2970, high: 2100, ..paper };
    let (text, again) = change(paper);
    assert_eq!(again.paper, paper, "{text}");
    assert!(text.contains("style:print-orientation=\"landscape\""));
    // How far they are from the edge is nothing without them, and is told.
    let mut document = opened(&plain("")).unwrap();
    document.paper.ends = [60, 125];
    let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
    assert_eq!(written.left, [("how far a head or a foot of pages is from the edge, as there is none".to_string(), 1)]);
    // In a new file nobody looks for that.
    let (new, _) = files::read(b"---\nwrite: 2 ends=6\n---\n\nText\n").unwrap();
    assert_eq!(new.paper.ends, [60; 2]);
    assert!(odt::write(&new, None, NONE, NOWHERE).unwrap().left.is_empty());
    // A layout of two kinds of pages, of which one gets a head, becomes two.
    let masters = [master("Standard", "", ""), master("Other", "", "")].concat();
    let mut editor = Editor::new(opened(&file("", "<text:p>Text</text:p>", &styles("", "", &masters, "1.3"))).unwrap());
    editor.head(None, false).unwrap();
    typed(&mut editor, "Head");
    let (now, again) = after(&editor.document);
    let text = heads(&now);
    assert!(text.contains("style:name=\"Wpm1\"") && text.contains("<style:master-page style:name=\"Other\" style:page-layout-name=\"Wpm1\">"), "{text}");
    assert_eq!(again.paper, editor.document.paper);
}

/// Comments and changes in them stay with them; a note has no place there.
#[test]
fn what_is_said_and_done_in_them() {
    let changes = "<text:tracked-changes><text:changed-region xml:id=\"ct1\" text:id=\"ct1\"><text:insertion><office:change-info><dc:creator xmlns:dc=\"http://purl.org/dc/elements/1.1/\">Ann</dc:creator><dc:date xmlns:dc=\"http://purl.org/dc/elements/1.1/\">2026-01-02T03:04:05</dc:date></office:change-info></text:insertion></text:changed-region></text:tracked-changes>";
    let bytes = plain(&format!("<style:header>{changes}<text:p>One <text:change-start text:change-id=\"ct1\"/>more<text:change-end text:change-id=\"ct1\"/></text:p></style:header>"));
    let document = opened(&bytes).unwrap();
    assert!(!document.recording && all(&document)[1].ends_with("[page-head] \"One \" | \"more\" +Ann"), "{}", all(&document)[1]);
    assert_eq!(others(&odt::write(&document, None, NONE, NOWHERE).unwrap().bytes, &bytes), [] as [&str; 0]);
    // One word more, one taken out, and the text as it was.
    let mut editor = Editor::new(document);
    editor.document.recording = true;
    editor.hand = Hand { who: "Eve".into(), when: "2026-12-30T11:00:00".into(), moved: false };
    editor.select(Place { paragraph: 1, at: 0 }, Place { paragraph: 1, at: 3 });
    editor.erase(true, false).unwrap();
    editor.document.recording = false;
    let (now, again) = after(&editor.document);
    assert!(all(&again)[1].ends_with("[page-head] \"One\" -Eve | \" \" | \"more\" +Ann"), "{}", all(&again)[1]);
    assert_eq!(others(&now, &bytes), ["styles.xml"]);
    let (document, _) = files::read(b"---\nwrite: 2\n---\n\nText[^1].\n\n[^1]: A note.\n\n[^page-head]: The head\n").unwrap();
    let mut document = document;
    let head = Ends::new(&document).get(HEAD).unwrap().start;
    let note = document.paragraphs[0].rich.spans().find(|(_, look)| look.object != 0).unwrap().1;
    let mut sign = Rich::default();
    sign.push("\u{fffc}", note);
    let mut noted = document.clone();
    noted.paragraphs[head].rich.replace(3..3, &sign);
    let written = odt::write(&noted, None, NONE, NOWHERE).unwrap();
    assert!(written.lost.is_none());
    assert_eq!(written.left, [("notes in the heads and feet of pages".to_string(), 1)]);
    let id = document.number();
    document.comments.insert(id, Comment { said: vec![Remark::new("Ann", "2026-12-30T10:00:00Z", "Which?")], done: false });
    let said = document.say(vec![id]);
    for run in &mut document.paragraphs[head].rich.runs { run.look.said = said; }
    let (now, again) = after(&document);
    assert!(heads(&now).contains("Which?") && !part(&now, "content.xml").contains("Which?"));
    assert_eq!(talks(&again).len(), 1);
}

/// Heads and feet made, changed and taken off at random in a file of three kinds of pages: what is read again is what was written.
// A name that a file has twice stands for the first of the two: a change in a head that is said once more would be one of the other.
#[test]
fn a_head_said_again_has_names_of_its_own() {
    let (document, _) = files::read(b"---\nwrite: 2\n---\n\nText\n\n[^page-foot]: Old [new]{.insertion author=\"Eve\" date=\"2026-12-30T10:00:00\"}\n\n[^first-page-head]: Head\n").unwrap();
    let (bytes, again) = after(&document);
    let named = part(&bytes, "styles.xml");
    assert_eq!(told(&again)[1..], ["page-foot: Old new", "first-page-head: Head", "first-page-foot: Old new"]);
    let ids = |what: &str| named.match_indices(what).map(|(at, _)| named[at + what.len()..].split('"').next().unwrap().to_string()).collect::<Vec<_>>();
    let (own, led) = (ids(" xml:id=\""), ids(" text:change-id=\""));
    assert_eq!(own.iter().collect::<std::collections::BTreeSet<_>>().len(), own.len(), "{own:?}");
    assert!(own.len() == 2 && led == [0, 0, 1, 1].map(|nth| own[nth].clone()), "{own:?} {led:?}\n{named}");
}

#[test]
fn any_change_comes_back() {
    let begins = OTHERS.replace("style:parent-style-name=\"Standard\"", "style:parent-style-name=\"Standard\" style:master-page-name=\"First\"");
    let masters = [master("First", " style:next-style-name=\"Standard\"", &format!("<style:header>{}</style:header>", words("One"))), master("Standard", "", &format!("<style:header><text:p text:style-name=\"P1\">Two</text:p></style:header><style:header-left>{}</style:header-left><style:footer>{}</style:footer>", words("Three"), words(PAGE)))].concat();
    let bytes = file(&begins, "<text:p text:style-name=\"P1\">Title</text:p><text:p>Text</text:p>", &styles(LETTERS, ROOM, &masters, "1.2"));
    for seed in 1..=rounds(400) {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut editor = Editor::new(match dice.roll(3) { 0 => Document { paragraphs: vec![Paragraph::default()], ..Document::default() }, 1 => opened(&twice()).unwrap(), _ => opened(&bytes).unwrap() });
        for _ in 0..1 + dice.roll(5) {
            match dice.roll(5) {
                0 => { let own = [dice.roll(2) == 0, dice.roll(2) == 0]; let paper = Paper { ends: [dice.roll(150) as u16, dice.roll(150) as u16], ..editor.document.paper }; editor.heads(own, paper).unwrap(); }
                1 => { let (number, foot) = ([None, Some(1), Some(2), Some(3)][dice.roll(4)], dice.roll(2) == 0); let own = Ends::new(&editor.document).on(&Stands { section: 0, first: number == Some(1), number }, foot); editor.head(own, foot).unwrap(); typed(&mut editor, "w"); }
                2 => { let number = [None, Some(1), Some(2), Some(3)][dice.roll(4)]; let own = Ends::new(&editor.document).on(&Stands { section: 0, first: number == Some(1), number }, true); editor.counted([Count::Page, Count::Pages][dice.roll(2)], own).unwrap(); }
                3 => { let end = *dice.one(&ENDS); editor.document.paragraphs.retain(|p| ends::of(p) != Some(end)); editor = Editor::new(editor.document.clone()); }
                // The first paragraph may have asked for the kind of its page.
                _ => if editor.document.paragraphs.iter().filter(|p| ends::of(p).is_none()).count() > 1 { editor.document.paragraphs.remove(0); editor = Editor::new(editor.document.clone()); },
            }
        }
        let pages = |document: &Document| { let ends = Ends::new(document); [1, 2, 3].map(|number| [false, true].map(|foot| ends.on(&Stands { section: 0, first: number == 1, number: Some(number) }, foot).and_then(|end| ends.get(end)).map_or(String::new(), |range| document.paragraphs[range].iter().map(|p| p.text().to_string()).collect::<Vec<_>>().join("|")))) };
        let written = odt::write(&editor.document, None, NONE, NOWHERE).unwrap();
        let again = opened(&written.bytes).unwrap();
        assert!(written.lost.is_none(), "seed {seed}");
        assert_eq!(pages(&again), pages(&editor.document), "seed {seed}\n{}", heads(&written.bytes));
        // The text begins and ends where it did, or their words are higher than they were; and they stand where they did.
        let own = Ends::new(&editor.document);
        for foot in [false, true] {
            let (a, b, side) = (again.paper, editor.document.paper, 2 * usize::from(foot));
            let head = ENDS.iter().any(|end| end.foot == foot && own.get(*end).is_some());
            assert!(a.margins[side] + 1 >= b.margins[side] && (head || a.margins[side] == b.margins[side]) && (!head || a.ends[usize::from(foot)].abs_diff(b.ends[usize::from(foot)]) <= 1), "seed {seed} {a:?} {b:?}\n{}", heads(&written.bytes));
        }
        let more = odt::write(&again, None, NONE, NOWHERE).unwrap();
        assert!(more.lost.is_none() && more.left.is_empty() && others(&more.bytes, &written.bytes).is_empty(), "seed {seed}");
    }
}

/// Pages are counted from the first one on here: a file that numbers them otherwise is told of, and stays so.
#[test]
fn other_numbers_are_told() {
    let told = vec![("other numbers of pages, or other digits for them".to_string(), 1)];
    let beside = |own: &str, field: &str, digits: &str| {
        let styles = styles("", ROOM, &master("Standard", "", &format!("<style:footer>{}</style:footer>", words(field))), "1.3").replace("style:num-format=\"1\"/><style:header", &format!("style:num-format=\"{digits}\"/><style:header"));
        let bytes = file(&format!("<style:style style:name=\"P1\" style:family=\"paragraph\"><style:paragraph-properties style:page-number=\"{own}\"/></style:style>"), "<text:p text:style-name=\"P1\">Text</text:p>", &styles);
        let document = opened(&bytes).unwrap();
        assert_eq!(others(&odt::write(&document, None, NONE, NOWHERE).unwrap().bytes, &bytes), [] as [&str; 0]);
        document.source.beside
    };
    for (own, digits, other) in [("auto", "1", false), ("1", "1", false), ("5", "1", true), ("0", "1", false), ("auto", "i", true)] { assert_eq!(beside(own, PAGE, digits), if other { told.clone() } else { vec![] }, "{own} {digits}"); assert!(beside(own, "Foot", digits).is_empty()); }
    // A number of another page, or in other digits, stays as the file has it.
    for field in ["<text:page-number text:select-page=\"next\">2</text:page-number>", "<text:page-number style:num-format=\"i\">i</text:page-number>"] {
        let mut document = opened(&plain(&format!("<style:footer>{}</style:footer>", words(field)))).unwrap();
        assert!(!document.things.iter().any(|thing| matches!(thing, Thing::Count(_))));
        put(&mut document, FOOT, "Page ");
        assert!(heads(&after(&document).0).contains(field));
    }
}
