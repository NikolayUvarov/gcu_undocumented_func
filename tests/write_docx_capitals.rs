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
        ("<w:caps/>", vec![("a", CAPITALS), ("b", CAPITALS), ("c", CAPITALS), ("d", 0), ("e", CAPITALS), ("f", CAPITALS), ("g", SMALL)]),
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

/// A file with a heading, the same of another style, and a paragraph of the text; what the styles of the two headings say of words.
fn styled(heading: &str, other: &str, runs: &str) -> Vec<u8> {
    let bytes = holding(&format!("<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr>{runs}</w:p><w:p><w:pPr><w:pStyle w:val=\"Shout\"/></w:pPr>{runs}</w:p><w:p><w:r><w:t>the text, which has more words than those</w:t></w:r></w:p>"));
    let own = |id: &str, name: &str, says: &str| format!("<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/><w:rPr>{says}</w:rPr></w:style>");
    let styles = part(&bytes, "word/styles.xml");
    let from = styles.find("<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"").expect("a style of headings");
    let to = from + styles[from..].find("</w:style>").unwrap() + "</w:style>".len();
    with(&bytes, &[("word/styles.xml", &(String::from(&styles[..from]) + &own("Heading1", "heading 1", heading) + &own("Shout", "Shout", other) + &styles[to..]))])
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

/// What a style of paragraphs says of capitals and lines under words is so of its kind, or else of its words (000-APP-0412).
#[test]
fn a_kind_has_them() {
    let runs = "<w:r><w:t>one</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>two</w:t></w:r>";
    for (says, words, mark) in [("<w:caps/>", "capitals=yes", CAPITALS), ("<w:smallCaps/>", "small-capitals=yes", SMALL), ("<w:u w:val=\"double\"/>", "underlined=yes", UNDERLINE), ("<w:caps/><w:smallCaps/>", "capitals=yes", CAPITALS)] {
        let bytes = styled(says, says, runs);
        let document = opened(&bytes).unwrap();
        let said = document.styles.said();
        assert!(said.iter().any(|(name, all)| *name == "heading-1" && all.split(' ').any(|one| one == words)), "{says}: {said:?}");
        // The words of the kind say nothing of it, those of the other style do, as no kind is it.
        assert_eq!(marks(&document), [("one", 0), ("two", STRONG)], "{says}");
        assert_eq!([seen(&document, 0), seen(&document, 1)], [[("one".into(), mark), ("two".into(), mark | STRONG)], [("one".into(), mark), ("two".into(), mark | STRONG)]], "{says}");
        assert_eq!((document.paragraphs[1].rich.look(0).marks, document.paragraphs[2].rich.look(0).marks), (mark, 0), "{says}");
        let same = made(&document);
        assert!(same.lost.is_none() && same.left.is_empty(), "{:?}", same.left);
        for name in ["word/document.xml", "word/styles.xml"] { assert_eq!(part(&same.bytes, name), part(&bytes, name), "{says}"); }
    }
    // Words that have it not take it from their paragraph, and the others say it themselves.
    let document = opened(&styled("<w:caps/><w:u w:val=\"single\"/>", "", "<w:r><w:rPr><w:caps w:val=\"0\"/></w:rPr><w:t>one</w:t></w:r><w:r><w:t>two</w:t></w:r>")).unwrap();
    assert_eq!((document.paragraphs[0].own.lacks(), marks(&document)), (CAPITALS, vec![("one", 0), ("two", CAPITALS)]));
    assert_eq!(seen(&document, 0), [("one".into(), UNDERLINE), ("two".into(), UNDERLINE | CAPITALS)]);
    // All capitals within small ones need nothing said of the paragraph.
    let document = opened(&styled("<w:smallCaps/>", "", "<w:r><w:rPr><w:caps/></w:rPr><w:t>one</w:t></w:r><w:r><w:t>two</w:t></w:r>")).unwrap();
    assert_eq!((document.paragraphs[0].own.lacks(), marks(&document)), (0, vec![("one", CAPITALS), ("two", 0)]));
}

/// Whatever a kind says in a file, here or of its words, what is set is what is read again.
#[test]
fn a_kind_is_written_with_them() {
    let all = ["", "<w:caps/>", "<w:smallCaps/>", "<w:u w:val=\"single\"/>"];
    for was in all { for run in ["", "<w:caps/>", "<w:smallCaps/><w:u w:val=\"none\"/>", "<w:caps w:val=\"0\"/>"] { for now in ["", "capitals=yes", "small-capitals=yes", "underlined=yes capitals=yes"] { for lacks in [0, CAPITALS, UNDERLINE | SMALL] { for mark in [0, CAPITALS, SMALL, UNDERLINE] {
        let mut document = opened(&styled(was, "", &format!("<w:r><w:rPr>{run}</w:rPr><w:t>one</w:t></w:r><w:r><w:t>two</w:t></w:r>"))).unwrap();
        document.styles = crate::styles::Styles::default();
        if !now.is_empty() { document.styles.takes("heading-1", now).unwrap(); }
        let p = &mut document.paragraphs[0];
        p.own = crate::styles::Says::lacking(lacks);
        p.rich.dress(0..3, |look| look.marks = look.marks & !(CAPITALS | SMALL | UNDERLINE) | mark);
        p.rich.dress(3..6, |look| look.marks &= !(CAPITALS | SMALL | UNDERLINE));
        p.origin = None;
        let want = seen(&document, 0);
        let written = made(&document);
        let (body, styles) = (part(&written.bytes, "word/document.xml"), part(&written.bytes, "word/styles.xml"));
        let again = opened(&written.bytes).unwrap();
        let case = format!("{was} {run} {now} {lacks} {mark}: {body} {}", &styles[styles.find("Heading1").unwrap()..][..400]);
        assert!(written.left.is_empty(), "{:?} {case}", written.left);
        assert_eq!(seen(&again, 0), want, "{case}");
        assert!(crate::office::looks::same(&again.styles, &document.styles), "{:?} {case}", again.styles.said());
    } } } } }
}
