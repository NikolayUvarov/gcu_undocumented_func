//! Words shown as capitals, or as small ones, in `.odt` files (000-APP-0410): `fo:text-transform` and `fo:font-variant`.
use super::*;

const ALL: &str = "fo:text-transform=\"uppercase\"";
const LITTLE: &str = "fo:font-variant=\"small-caps\"";
/// A file with one paragraph, of a style that says this of its words, and its words: each with what is said of it by itself.
fn file(style: &str, words: &[(&str, &str)]) -> Vec<u8> {
    let says = |name: &str, family: &str, says: &str| format!("<style:style style:name=\"{name}\" style:family=\"{family}\"><style:text-properties {says}/></style:style>");
    let styles: String = words.iter().enumerate().map(|(nth, word)| says(&format!("W{nth}"), "text", word.0)).collect::<String>() + &says("L", "paragraph", style);
    let body: String = words.iter().enumerate().map(|(nth, word)| format!("<text:span text:style-name=\"W{nth}\">{}</text:span>", word.1)).collect();
    let bytes = holding(&format!("<text:p text:style-name=\"L\">{body}</text:p>"));
    let content = part(&bytes, "content.xml").replace("<office:automatic-styles/>", "<office:automatic-styles></office:automatic-styles>").replacen("<office:automatic-styles>", &(String::from("<office:automatic-styles>") + &styles), 1);
    with(&bytes, &[("content.xml", &content)])
}
fn marks(document: &Document) -> Vec<(&str, Marks)> { let rich = &document.paragraphs[0].rich; rich.spans().map(|(range, look)| (&rich.text[range], look.marks)).collect() }

#[test]
fn capitals_are_read() {
    let (none, plain) = ("fo:text-transform=\"none\"", "fo:font-variant=\"normal\"");
    let (both, turned, off) = (format!("{ALL} {LITTLE}"), format!("{none} {LITTLE}"), format!("{none} {plain}"));
    let words = [("", "a"), (ALL, "b"), (LITTLE, "c"), (&*both, "d"), (&*turned, "e"), (&*off, "f"), ("fo:text-transform=\"capitalize\"", "g")];
    for (style, want) in [
        ("", vec![("a", 0), ("b", CAPITALS), ("c", SMALL), ("d", CAPITALS), ("e", SMALL), ("f", 0), ("g", 0)]),
        (ALL, vec![("a", CAPITALS), ("b", CAPITALS), ("c", SMALL), ("d", CAPITALS), ("e", SMALL), ("f", 0), ("g", 0)]),
        (LITTLE, vec![("a", SMALL), ("b", CAPITALS), ("c", SMALL), ("d", CAPITALS), ("e", SMALL), ("f", 0), ("g", SMALL)]),
    ] {
        let bytes = file(style, &words);
        let document = opened(&bytes).unwrap();
        assert_eq!(marks(&document), want, "{style}");
        let same = odt::write(&document, None, NONE, NOWHERE).unwrap();
        assert!(same.lost.is_none());
        assert_eq!(part(&same.bytes, "content.xml"), part(&bytes, "content.xml"), "{style}");
    }
}

/// Whatever a style says and whatever was said before, what is set here is what is read again.
#[test]
fn capitals_are_written() {
    for style in ["", ALL, LITTLE] { for says in ["", ALL, LITTLE, "fo:text-transform=\"none\"", "fo:font-weight=\"bold\""] { for mark in [0, CAPITALS, SMALL] {
        let mut document = opened(&file(style, &[(says, "words"), ("", " more")])).unwrap();
        let bold = document.paragraphs[0].rich.look(0).marks & STRONG;
        let p = &mut document.paragraphs[0];
        p.rich.dress(0..5, |look| look.marks = look.marks & !(CAPITALS | SMALL) | mark);
        p.origin = None;
        let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
        let content = part(&written.bytes, "content.xml");
        assert!(written.lost.is_none(), "{style} {says} {mark}: {content}");
        assert_eq!(opened(&written.bytes).unwrap().paragraphs[0].rich.look(0).marks, bold | mark, "{style} {says}: {content}");
    } } }
    let content = part(&odt::write(&files::read(b"---\nwrite: 2\n---\n\n[a]{.caps} [b]{.smallcaps}\n").unwrap().0, None, NONE, NOWHERE).unwrap().bytes, "content.xml");
    assert!(content.contains(ALL) && content.contains(LITTLE), "{content}");
}
