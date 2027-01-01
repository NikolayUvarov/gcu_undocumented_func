//! Words shown as capitals, or as small ones, in `.docx` files (000-APP-0410): `w:caps` and `w:smallCaps`, of words and of styles.
use super::*;

/// A file whose text has these runs, all of a style of words that says this.
fn file(style: &str, runs: &[(&str, &str)]) -> Vec<u8> {
    let runs: String = runs.iter().map(|(says, words)| format!("<w:r><w:rPr><w:rStyle w:val=\"Loud\"/>{says}</w:rPr><w:t xml:space=\"preserve\">{words}</w:t></w:r>")).collect();
    let bytes = holding(&format!("<w:p>{runs}</w:p>"));
    let styles = part(&bytes, "word/styles.xml").replace("</w:styles>", &format!("<w:style w:type=\"character\" w:styleId=\"Loud\"><w:name w:val=\"Loud\"/><w:rPr>{style}</w:rPr></w:style></w:styles>"));
    with(&bytes, &[("word/styles.xml", &styles)])
}
fn marks(document: &Document) -> Vec<(&str, Marks)> { let rich = &document.paragraphs[0].rich; rich.spans().map(|(range, look)| (&rich.text[range], look.marks)).collect() }

#[test]
fn capitals_are_read() {
    let runs = [("", "a"), ("<w:caps/>", "b"), ("<w:smallCaps/>", "c"), ("<w:caps w:val=\"0\"/>", "d"), ("<w:smallCaps w:val=\"0\"/>", "e"), ("<w:caps/><w:smallCaps/>", "f"), ("<w:caps w:val=\"0\"/><w:smallCaps/>", "g")];
    for (style, want) in [
        ("", vec![("a", 0), ("b", CAPITALS), ("c", SMALL), ("d", 0), ("e", 0), ("f", CAPITALS), ("g", SMALL)]),
        ("<w:caps/>", vec![("a", CAPITALS), ("b", CAPITALS), ("c", SMALL), ("d", 0), ("e", CAPITALS), ("f", CAPITALS), ("g", SMALL)]),
        ("<w:smallCaps/>", vec![("a", SMALL), ("b", CAPITALS), ("c", SMALL), ("d", SMALL), ("e", 0), ("f", CAPITALS), ("g", SMALL)]),
    ] {
        let bytes = file(style, &runs);
        let document = opened(&bytes).unwrap();
        assert_eq!(marks(&document), want, "{style}");
        assert_eq!(document.paragraphs[0].text(), "abcdefg");
        let same = made(&document);
        assert!(same.lost.is_none() && same.left.is_empty());
        assert_eq!(part(&same.bytes, "word/document.xml"), part(&bytes, "word/document.xml"), "{style}");
    }
}

/// Whatever a style says and whatever was said before, what is set here is what is read again.
#[test]
fn capitals_are_written() {
    for style in ["", "<w:caps/>", "<w:smallCaps/>"] { for says in ["", "<w:caps/>", "<w:smallCaps/>", "<w:caps w:val=\"0\"/>", "<w:b/><w:caps w:val=\"0\"/><w:smallCaps/><w:spacing w:val=\"20\"/>"] { for mark in [0, CAPITALS, SMALL] {
        let mut document = opened(&file(style, &[(says, "words"), ("", " more")])).unwrap();
        let bold = document.paragraphs[0].rich.look(0).marks & STRONG;
        let p = &mut document.paragraphs[0];
        p.rich.dress(0..5, |look| look.marks = look.marks & !(CAPITALS | SMALL) | mark);
        p.origin = None;
        let written = made(&document);
        let body = part(&written.bytes, "word/document.xml");
        assert!(written.lost.is_none() && written.left.is_empty(), "{style} {says} {mark}: {:?} {body}", written.left);
        assert_eq!(opened(&written.bytes).unwrap().paragraphs[0].rich.look(0).marks, bold | mark, "{style} {says}: {body}");
        // What else is said of them stays.
        assert_eq!(body.contains("<w:spacing w:val=\"20\"/>"), says.contains("w:spacing"), "{body}");
    } } }
    // In a file of our own each has its name.
    let body = |text: &str| part(&made(&files::read(format!("---\nwrite: 2\n---\n\n{text}\n").as_bytes()).unwrap().0).bytes, "word/document.xml");
    assert!(body("[a]{.caps}").contains("<w:rPr><w:caps/></w:rPr>"), "{}", body("[a]{.caps}"));
    assert!(body("[a]{.smallcaps}").contains("<w:rPr><w:smallCaps/></w:rPr>"), "{}", body("[a]{.smallcaps}"));
}
