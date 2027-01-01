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

/// A file with a heading, the same words in another style, and a paragraph of the text; what the styles of the two say of words.
fn styled(heading: &str, other: &str, words: &[(&str, &str)]) -> Vec<u8> {
    let all: String = words.iter().enumerate().map(|(nth, (_, word))| format!("<text:span text:style-name=\"W{nth}\">{word}</text:span>")).collect();
    let bytes = holding(&format!("<text:h text:style-name=\"Heading_20_1\" text:outline-level=\"1\">{all}</text:h><text:p text:style-name=\"Shout\">{all}</text:p><text:p text:style-name=\"Standard\">the text, which has more words than those</text:p>"));
    let own: String = words.iter().enumerate().map(|(nth, (says, _))| format!("<style:style style:name=\"W{nth}\" style:family=\"text\"><style:text-properties {says}/></style:style>")).collect();
    let content = part(&bytes, "content.xml").replace("<office:automatic-styles/>", "<office:automatic-styles></office:automatic-styles>").replacen("<office:automatic-styles>", &(String::from("<office:automatic-styles>") + &own), 1);
    let styles = part(&bytes, "styles.xml");
    let from = styles.find("<style:style style:name=\"Heading_20_1\"").unwrap();
    let to = from + styles[from..].find("</style:style>").unwrap() + "</style:style>".len();
    let one = |name: &str, more: &str, says: &str| format!("<style:style style:name=\"{name}\" style:family=\"paragraph\" style:parent-style-name=\"Standard\"{more}><style:text-properties {says}/></style:style>");
    let styles = String::from(&styles[..from]) + &one("Heading_20_1", " style:display-name=\"Heading 1\" style:default-outline-level=\"1\"", heading) + &one("Shout", "", other) + &styles[to..];
    with(&bytes, &[("content.xml", &content), ("styles.xml", &styles)])
}
/// The marks of each stretch of words as it is shown: its own and those of its kind.
fn seen(document: &Document, at: usize) -> Vec<(String, Marks)> {
    let mut seen: Vec<(String, Marks)> = Vec::new();
    let (paragraph, all) = (&document.paragraphs[at], document.styles.manner(&document.paragraphs[at]).marks());
    for (range, look) in paragraph.rich.spans() {
        let (words, marks) = (&paragraph.rich.text[range], cased(look.marks | all));
        match seen.last_mut() { Some(last) if last.1 == marks => last.0 += words, _ => seen.push((words.into(), marks)) }
    }
    seen
}
const LINE: &str = "style:text-underline-style=\"solid\"";

/// What a style of paragraphs says of capitals and lines under words is so of its kind, or else of its words (000-APP-0412).
#[test]
fn a_kind_has_them() {
    let both = format!("{ALL} {LITTLE}");
    for (says, words, mark) in [(ALL, "capitals=yes", CAPITALS), (LITTLE, "small-capitals=yes", SMALL), (LINE, "underlined=yes", UNDERLINE), (&*both, "capitals=yes", CAPITALS)] {
        let bytes = styled(says, says, &[("", "one"), ("fo:font-weight=\"bold\"", "two")]);
        let document = opened(&bytes).unwrap();
        let said = document.styles.said();
        assert!(said.iter().any(|(name, all)| *name == "heading-1" && all.split(' ').any(|one| one == words)), "{says}: {said:?}");
        assert_eq!(marks(&document), [("one", 0), ("two", STRONG)], "{says}");
        assert_eq!([seen(&document, 0), seen(&document, 1)], [[("one".into(), mark), ("two".into(), mark | STRONG)], [("one".into(), mark), ("two".into(), mark | STRONG)]], "{says}");
        assert_eq!((document.paragraphs[1].rich.look(0).marks, document.paragraphs[2].rich.look(0).marks), (mark, 0), "{says}");
        let same = odt::write(&document, None, NONE, NOWHERE).unwrap();
        assert!(same.lost.is_none());
        for name in ["content.xml", "styles.xml"] { assert_eq!(part(&same.bytes, name), part(&bytes, name), "{says}"); }
    }
    // One of the two takes the place of the other, by itself or by its style.
    let document = opened(&styled(ALL, "", &[(LITTLE, "one"), ("", "two")])).unwrap();
    assert_eq!((document.paragraphs[0].own.lacks(), marks(&document)), (CAPITALS, vec![("one", SMALL), ("two", CAPITALS)]));
    let document = opened(&styled(LITTLE, "", &[(ALL, "one"), ("", "two")])).unwrap();
    assert_eq!((document.paragraphs[0].own.lacks(), marks(&document)), (0, vec![("one", CAPITALS), ("two", 0)]));
}

/// Whatever a kind says in a file, here or of its words, what is set is what is read again.
#[test]
fn a_kind_is_written_with_them() {
    let all = ["", ALL, LITTLE, LINE];
    for was in all { for says in ["", ALL, LITTLE, "fo:text-transform=\"none\" style:text-underline-style=\"none\""] { for now in ["", "capitals=yes", "small-capitals=yes", "underlined=yes capitals=yes"] { for lacks in [0, CAPITALS, UNDERLINE | SMALL] { for mark in [0, CAPITALS, SMALL, UNDERLINE] {
        let mut document = opened(&styled(was, "", &[(says, "one"), ("", "two")])).unwrap();
        document.styles = crate::styles::Styles::default();
        if !now.is_empty() { document.styles.takes("heading-1", now).unwrap(); }
        let p = &mut document.paragraphs[0];
        p.own = crate::styles::Says::lacking(lacks);
        p.rich.dress(0..3, |look| look.marks = look.marks & !(CAPITALS | SMALL | UNDERLINE) | mark);
        p.rich.dress(3..6, |look| look.marks &= !(CAPITALS | SMALL | UNDERLINE));
        p.origin = None;
        let want = seen(&document, 0);
        let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
        let (content, styles) = (part(&written.bytes, "content.xml"), part(&written.bytes, "styles.xml"));
        let again = opened(&written.bytes).unwrap();
        let case = format!("{was} {says} {now} {lacks} {mark}: {content} {}", &styles[styles.find("\"Heading_20_1\"").unwrap()..][..400]);
        assert_eq!(seen(&again, 0), want, "{case}");
        assert!(crate::office::looks::same(&again.styles, &document.styles), "{:?} {case}", again.styles.said());
    } } } } }
}
