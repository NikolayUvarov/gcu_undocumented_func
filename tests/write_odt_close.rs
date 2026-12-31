//! Paragraphs of one style without room between them in `.odt` files (000-APP-0385): `style:contextual-spacing` is said of a style there,
//! and two paragraphs stand close if they are of one with a name, which `write` knows only as one kind.
use super::*;

const CLOSE: &str = "style:contextual-spacing=\"true\"";
/// A file whose text has these paragraphs: of styles of its own, `C` that are close and made of the text's, `O` that are close and
/// made of another one of the same kind, and `T` that is not close.
fn file(lines: &[(&str, &str)]) -> Vec<u8> {
    let own = |name: &str, of: &str, says: &str| format!("<style:style style:name=\"{name}\" style:family=\"paragraph\" style:parent-style-name=\"{of}\"><style:paragraph-properties {says}/></style:style>");
    let styles = [own("C", "Text_20_body", CLOSE), own("O", "Other", CLOSE), own("T", "Text_20_body", "fo:text-indent=\"0mm\"")].concat();
    let body: String = lines.iter().map(|(style, words)| format!("<text:p text:style-name=\"{style}\">{words}</text:p>")).collect();
    let bytes = holding(&body);
    let content = part(&bytes, "content.xml").replace("<office:automatic-styles/>", "<office:automatic-styles></office:automatic-styles>").replacen("<office:automatic-styles>", &(String::from("<office:automatic-styles>") + &styles), 1);
    let named = part(&bytes, "styles.xml").replacen("</office:styles>", "<style:style style:name=\"Other\" style:family=\"paragraph\" style:parent-style-name=\"Text_20_body\"/></office:styles>", 1);
    with(&bytes, &[("content.xml", &content), ("styles.xml", &named)])
}
fn told(document: &Document) -> Vec<(Option<bool>, Option<u16>, Option<u16>)> { document.paragraphs.iter().map(|p| (p.own.close, p.own.above, p.own.below)).collect() }

#[test]
fn styles_are_compared_there() {
    let bytes = file(&[("C", "one"), ("C", "two"), ("O", "three"), ("O", "four"), ("T", "five"), ("C", "six")]);
    let document = opened(&bytes).unwrap();
    assert_eq!(told(&document), [(Some(true), None, None), (Some(false), Some(0), None), (Some(true), None, None), (Some(false), Some(0), None), (None, None, None), (Some(true), None, None)]);
    assert_eq!(part(&odt::write(&document, None, NONE, NOWHERE).unwrap().bytes, "content.xml"), part(&bytes, "content.xml"));
}

/// Set here for paragraphs whose styles differ in the file, it is said of the room there; else as such files say it.
#[test]
fn it_is_set_here() {
    let mut document = opened(&file(&[("T", "one"), ("T", "two"), ("O", "three")])).unwrap();
    for paragraph in &mut document.paragraphs[..2] { (paragraph.own.close, paragraph.origin) = (Some(true), None); }
    let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
    let content = part(&written.bytes, "content.xml");
    assert!(written.lost.is_none());
    let again = opened(&written.bytes).unwrap();
    assert_eq!(told(&again)[..2], [(Some(true), None, None), (None, None, Some(0))], "{content}");
    assert_eq!(content.matches(CLOSE).count(), 3, "{content}");
    // A kind that says it.
    let mut document = files::read(b"---\nwrite: 2\nwrite-body: room-between=no\n---\n\none\n\ntwo\n\n{room-between=yes}\nthree\n").unwrap().0;
    let bytes = odt::write(&document, None, NONE, NOWHERE).unwrap().bytes;
    assert!(part(&bytes, "styles.xml").contains(CLOSE) && !part(&bytes, "content.xml").contains(CLOSE) && part(&bytes, "content.xml").contains("style:contextual-spacing=\"false\""));
    document = opened(&bytes).unwrap();
    assert_eq!((document.styles.of(0).close, document.paragraphs.iter().map(|p| crate::usual::close(&document.styles, p)).collect::<Vec<_>>()), (true, vec![true, true, false]));
}
