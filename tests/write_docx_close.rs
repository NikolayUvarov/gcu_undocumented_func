//! Paragraphs of one style without room between them in `.docx` files (000-APP-0385): `w:contextualSpacing` is said of a style there, and
//! two paragraphs stand close if they are of one, which `write` knows only as one kind.
use super::*;
use crate::styles::Says;

/// Normal has 8 points below it; List Paragraph is made of it and close.
const STYLES: &str = "<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"160\"/></w:pPr></w:style><w:style w:type=\"paragraph\" w:styleId=\"ListParagraph\"><w:name w:val=\"List Paragraph\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:contextualSpacing/></w:pPr></w:style></w:styles>";
const NUMBERS: &str = "<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>";
const LIST: &str = "<w:pStyle w:val=\"ListParagraph\"/>";
const ITEM: &str = "<w:pStyle w:val=\"ListParagraph\"/><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>";
const CLOSE: &str = "<w:contextualSpacing/>";

fn line(look: &str, text: &str) -> String { format!("<w:p><w:pPr>{look}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>") }
fn file(lines: &[(&str, &str)]) -> Vec<u8> {
    // A list makes the writer add the part that has its numbers.
    let listed = made(&files::read(b"1. a\n").unwrap().0).bytes;
    let text = part(&listed, "word/document.xml");
    let body: String = lines.iter().map(|(look, text)| line(look, text)).collect();
    with(&listed, &[("word/document.xml", &[&text[..text.find("<w:body>").unwrap() + 8], &body, &text[text.rfind("<w:sectPr").unwrap()..]].concat()), ("word/styles.xml", STYLES), ("word/numbering.xml", NUMBERS)])
}
/// What each paragraph says of it, and the room it says it has.
fn told(document: &Document) -> Vec<(Option<bool>, Option<u16>, Option<u16>)> { document.paragraphs.iter().map(|p| (p.own.close, p.own.above, p.own.below)).collect() }
const NONE_SAID: (Option<bool>, Option<u16>, Option<u16>) = (None, None, None);

/// Between two of one style there is no room, as far as each of them says so; one of another style beside it has its room, though it
/// is of the same kind here.
#[test]
fn styles_are_compared_there() {
    let bytes = file(&[(LIST, "one"), (LIST, "two"), ("", "three"), (CLOSE, "four"), (CLOSE, "five"), (LIST, "six")]);
    let document = opened(&bytes).unwrap();
    assert_eq!(told(&document), [
        (Some(true), None, None),
        // Close to the first, and not to the third: what is left out is said in points.
        (Some(false), Some(0), None),
        NONE_SAID,
        (Some(true), None, None),
        (Some(false), Some(0), None),
        // Here it is of the kind of the one before it; there is no room above it to be left out.
        (Some(true), None, None),
    ]);
    assert_eq!(part(&made(&document).bytes, "word/document.xml"), part(&bytes, "word/document.xml"));
}

/// A list ends with its last item: what follows it in the same style is as close to it as another item.
#[test]
fn a_list_and_what_is_beside_it() {
    let bytes = file(&[(LIST, "one"), (ITEM, "two"), (ITEM, "three"), (LIST, "four"), ("", "five"), (ITEM, "six"), (ITEM, "seven"), ("", "eight")]);
    let mut document = opened(&bytes).unwrap();
    assert!(matches!(document.paragraphs[1].within[..], [Frame::Item(Item { loose: false, .. })]));
    assert_eq!(told(&document), [(Some(false), None, Some(0)), NONE_SAID, (None, None, Some(0)), (Some(false), Some(0), None), NONE_SAID, NONE_SAID, NONE_SAID, NONE_SAID]);
    assert_eq!(part(&made(&document).bytes, "word/document.xml"), part(&bytes, "word/document.xml"));
    // Written again after its words changed it is as it was, and says no more than it did.
    for nth in [2, 6] { let mut rich = Rich::default(); rich.push("other", Look::default()); (document.paragraphs[nth].rich, document.paragraphs[nth].origin) = (rich, None); }
    let written = made(&document);
    assert!(written.lost.is_none());
    assert_eq!(told(&opened(&written.bytes).unwrap()), told(&document));
    assert_eq!(part(&written.bytes, "word/document.xml").matches("w:contextualSpacing").count(), 0);
}

/// A style that says it: the kind says it, and one that has room all the same.
#[test]
fn a_kind_says_it() {
    let styles = STYLES.replacen("<w:spacing w:after=\"160\"/>", "<w:spacing w:after=\"160\"/><w:contextualSpacing/>", 1);
    let bytes = with(&file(&[("", "one"), ("", "two"), ("<w:contextualSpacing w:val=\"0\"/>", "three"), ("", "four")]), &[("word/styles.xml", &styles)]);
    let mut document = opened(&bytes).unwrap();
    assert_eq!((document.styles.of(0).close, told(&document)), (true, vec![NONE_SAID, NONE_SAID, (Some(false), None, None), NONE_SAID]));
    // Taken from the kind it is taken from the style; the others say nothing.
    document.styles.all[0].close = Some(false);
    let written = made(&document);
    let again = opened(&written.bytes).unwrap();
    assert!(written.lost.is_none() && !again.styles.of(0).close, "{}", part(&written.bytes, "word/styles.xml"));
    assert_eq!(part(&written.bytes, "word/document.xml"), part(&bytes, "word/document.xml"));
}

/// Set here for paragraphs whose styles differ in the file, it is said of the room there.
#[test]
fn it_is_set_where_styles_differ() {
    let mut document = opened(&file(&[("", "one"), (&LIST.replace("ListParagraph", "Other"), "two"), ("", "three")])).unwrap();
    let styles = STYLES.replace("</w:styles>", "<w:style w:type=\"paragraph\" w:styleId=\"Other\"><w:name w:val=\"Other\"/><w:basedOn w:val=\"Normal\"/></w:style></w:styles>");
    document = opened(&with(&document.source.package, &[("word/styles.xml", &styles)])).unwrap();
    for paragraph in &mut document.paragraphs { (paragraph.own.close, paragraph.origin) = (Some(true), None); }
    let written = made(&document);
    let body = part(&written.bytes, "word/document.xml");
    // Each keeps its style.
    assert!(written.lost.is_none() && body.contains("<w:pStyle w:val=\"Other\"/>"), "{body}");
    assert_eq!(told(&opened(&written.bytes).unwrap()), [(None, None, Some(0)), (None, None, Some(0)), (Some(true), None, None)], "{body}");
    // All of one style are said so.
    let mut document = files::read(b"one\n\ntwo\n\nthree\n").unwrap().0;
    for paragraph in &mut document.paragraphs { paragraph.own = Says { close: Some(true), ..Says::default() }; }
    let written = made(&document);
    assert_eq!(told(&opened(&written.bytes).unwrap()), [(Some(true), None, None); 3]);
    assert_eq!(part(&written.bytes, "word/document.xml").matches("<w:contextualSpacing/>").count(), 3);
}
