//! Sheets of several sizes in `.docx` files (000-APP-0384): sections that begin pages, those that are made for parts of the text, and
//! those that end in something that is kept whole. What the papers of single sections say is in tests/write_papers.rs.
use super::*;
use crate::paper::Paper;
use crate::sheets::papers;

const TALL: &str = "<w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1417\" w:header=\"709\" w:footer=\"709\" w:gutter=\"0\"/>";
const WIDE: &str = "<w:pgSz w:w=\"16838\" w:h=\"11906\" w:orient=\"landscape\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1417\" w:header=\"709\" w:footer=\"709\" w:gutter=\"0\"/>";
fn section(kind: &str, paper: &str, more: &str) -> String { format!("<w:sectPr>{}{paper}{more}</w:sectPr>", if kind.is_empty() { String::new() } else { format!("<w:type w:val=\"{kind}\"/>") }) }
fn line(text: &str) -> String { format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>") }
fn ending(text: &str, section: &str) -> String { format!("<w:p><w:pPr>{section}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>") }
/// A file with this body, and the last section it has.
fn file(body: &str, last: &str) -> Vec<u8> {
    let bytes = holding(body);
    let text = part(&bytes, "word/document.xml");
    let at = text.rfind("<w:sectPr").unwrap();
    with(&bytes, &[("word/document.xml", &[&text[..at], last, &text[text.rfind("</w:body>").unwrap()..]].concat())])
}
fn sizes(document: &Document) -> String { papers(document).into_iter().map(|(nth, paper)| format!("{nth}:{}", paper.size("x"))).collect::<Vec<_>>().join(" ") }
fn round(document: &Document) -> (Document, String) {
    let written = made(document);
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?} {:?}", written.lost, written.left);
    let again = opened(&written.bytes).unwrap();
    // The end of a section behind a table is a paragraph more.
    let only = |document: &Document| papers(document).into_iter().map(|(_, paper)| paper).collect::<Vec<_>>();
    assert_eq!(only(&again), only(document));
    (again, part(&written.bytes, "word/document.xml"))
}

#[test]
fn parts_become_sections() {
    let text = "---\nwrite: 2\n---\n\none\n\n{paper=A4-landscape margins=20,20,20,25}\n| a |\n| --- |\n\n{paper=A4 margins=20,20,20,25}\nthree\n\n{page-break}\nfour\n";
    let (mut again, body) = round(&files::read(text.as_bytes()).unwrap().0);
    // Each but the last ends in a paragraph: that of a table in one of its own.
    assert_eq!((body.matches("<w:sectPr").count(), body.matches("w:orient=\"landscape\"").count(), body.matches("<w:type w:val=\"nextPage\"/>").count() + 1), (3, 1, 3), "{body}");
    assert_eq!(again.paragraphs.iter().map(|p| p.text().trim_matches(OBJECT)).filter(|text| !text.is_empty()).collect::<Vec<_>>(), ["one", "a", "three", "four"]);
    // One part more within the last one, and then none but the first.
    let four = again.paragraphs.iter().position(|p| p.text() == "four").unwrap();
    (again.paragraphs[four].page, again.paragraphs[four].origin) = (Paper { wide: 1480, high: 2100, ..Paper::default() }.into(), None);
    let (mut again, _) = round(&again);
    for paragraph in &mut again.paragraphs { if paragraph.page.sheet().is_some() { (paragraph.page, paragraph.origin) = (true.into(), None); } }
    assert_eq!(sizes(&round(&again).0), "0:210x297");
}

/// A section that goes on in the middle of a page is none here, whatever it says of its sheet; one that begins a page is, on the same
/// paper too.
#[test]
fn only_sections_that_begin_a_page_are_parts() {
    let cols = "<w:cols w:num=\"2\" w:space=\"708\"/>";
    for (kind, wanted, page) in [("nextPage", "0:210x297 1:297x210", true), ("", "0:210x297 1:297x210", true), ("oddPage", "0:210x297 1:297x210", true), ("continuous", "0:297x210", false), ("nextColumn", "0:297x210", false)] {
        // How a section begins is said at its own end.
        let bytes = file(&[ending("one", &section("", TALL, "")), line("two, which is longer")].concat(), &section(kind, WIDE, cols));
        let document = opened(&bytes).unwrap();
        assert_eq!((sizes(&document).as_str(), document.paragraphs[1].page.on()), (wanted, page), "{kind}");
        assert_eq!(part(&made(&document).bytes, "word/document.xml"), part(&bytes, "word/document.xml"), "{kind}");
    }
    let same = opened(&file(&[ending("one", &section("", TALL, "")), line("two")].concat(), &section("nextPage", TALL, cols))).unwrap();
    assert!(sizes(&same) == "0:210x297" && same.paragraphs[1].page.on());
}

/// A section may end in the middle of what is kept as the file has it: what comes after that begins the next part.
#[test]
fn a_section_ends_in_an_index() {
    let field = |kind: &str| format!("<w:r><w:fldChar w:fldCharType=\"{kind}\"/></w:r>");
    let begins = format!("<w:p>{}<w:r><w:instrText xml:space=\"preserve\"> INDEX \\c \"2\" </w:instrText></w:r>{}<w:r><w:t>apple, 1</w:t></w:r></w:p>", field("begin"), field("separate"));
    let ends = format!("<w:p><w:pPr>{}</w:pPr>{}</w:p>", section("continuous", TALL, "<w:cols w:num=\"2\"/>"), field("end"));
    let body = [line("one"), ending("before", &section("", TALL, "")), begins, line("pear, 2"), ends, line("a wide table"), line("and more of it")].concat();
    let bytes = file(&body, &section("nextPage", WIDE, ""));
    let document = opened(&bytes).unwrap();
    let wide = document.paragraphs.iter().position(|p| p.text() == "a wide table").unwrap();
    assert_eq!(sizes(&document), format!("0:210x297 {wide}:297x210"));
    assert_eq!(part(&made(&document).bytes, "word/document.xml"), part(&bytes, "word/document.xml"));
    // Another paper of the part after it changes only its section.
    let mut other = document.clone();
    (other.paragraphs[wide].page, other.paragraphs[wide].origin) = (Paper { wide: 4200, high: 2970, ..*other.paragraphs[wide].page.sheet().unwrap() }.into(), None);
    let (_, now) = round(&other);
    assert!(now.contains(&section("continuous", TALL, "<w:cols w:num=\"2\"/>")) && now.contains(&section("", TALL, "")) && now.contains("w:w=\"23811\" w:h=\"16838\"") && !now.contains("w:w=\"16838\" w:h=\"11906\""), "{now}");
}

/// Another kind of file says a section's paper and its page as well; its columns, and that it begins on an odd page, it does not.
#[test]
fn what_a_section_says_beside_its_paper_is_told() {
    let told = |kind: &str, more: &str| { let document = opened(&file(&[ending("one", &section("", TALL, more)), line("two")].concat(), &section(kind, WIDE, ""))).unwrap(); files::in_words(&files::marked(&document, Default::default()).left) };
    assert_eq!(told("nextPage", ""), Vec::<String>::new());
    assert_eq!(told("", "<w:cols w:space=\"708\"/><w:docGrid w:linePitch=\"360\"/>"), Vec::<String>::new());
    assert_eq!(told("nextPage", "<w:cols w:num=\"2\"/>"), ["sections, whose paragraphs stay"]);
    assert_eq!(told("nextPage", "<w:pgNumType w:start=\"5\"/>"), ["sections, whose paragraphs stay"]);
}
