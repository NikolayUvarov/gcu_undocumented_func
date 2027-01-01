//! Lists of contents in `.docx` files (258-APP-0367), for tests/write_docx_host.rs.
use super::*;

/// The paragraphs of a list in a text, each as its words with what stands for tabs; without the last one if that has none.
fn lines(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = raw.split("</w:p>").map(|paragraph| {
        let (mut words, mut rest) = (String::new(), paragraph.rsplit_once("</w:pPr>").map_or(paragraph, |(_, rest)| rest));
        while let Some(at) = rest.find('<') {
            rest = &rest[at..];
            let end = rest.find('>').map_or(rest.len(), |at| at + 1);
            let tag = &rest[..end];
            rest = &rest[end..];
            if tag == "<w:tab/>" { words.push('|'); } else if (tag == "<w:t>" || tag.starts_with("<w:t ")) && !tag.ends_with("/>") { let to = rest.find("</w:t>").unwrap(); mind::xml::unescape(&rest[..to], &mut words); }
        }
        words.split_whitespace().collect::<Vec<_>>().join(" ").replace(" |", "|").replace("| ", "|")
    }).collect();
    while out.last().is_some_and(String::is_empty) { out.pop(); }
    out
}

/// MIND_LIST: files. What lists they have; each list is made again from its headings and compared with what the file has.
#[test]
#[ignore]
fn lists_of_real_files() {
    let (mut lists, mut kept, mut same, mut all) = (0, 0, 0, 0);
    for path in std::fs::read_to_string(std::env::var("MIND_LIST").expect("MIND_LIST")).unwrap().lines() {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let Ok(document) = docx::read(&bytes) else { continue };
        let name = path.rsplit('/').next().unwrap();
        for thing in &document.things { if let Thing::Kept(one) = thing { if one.what == "contents" { kept += 1; println!("{name}: kept, {:?}", one.file.split("TOC").nth(1).map(|rest| rest.chars().take(60).collect::<String>())); } } }
        let there: Vec<usize> = (0..document.paragraphs.len()).filter(|&at| matches!(document.paragraphs[at].kind, Kind::Contents(_))).collect();
        if there.is_empty() { continue; }
        let left = docx::write(&with_source(&document, &bytes), None, NONE, NOWHERE).unwrap();
        let text = |bytes: &[u8]| { let text = part(bytes, "word/document.xml"); text[text.find("<w:body").unwrap()..].to_string() };
        assert!(left.lost.is_none() && text(&left.bytes) == text(&bytes), "{name}: changed");
        let mut anew = with_source(&document, &bytes);
        anew.source.heads = Default::default();
        let written = docx::write(&anew, None, NONE, NOWHERE).unwrap();
        if written.lost.is_some() { println!("{name}: LOST {:?}", written.lost); }
        if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{name}"), &written.bytes).unwrap(); }
        let again = docx::read(&written.bytes).unwrap();
        for at in there {
            lists += 1;
            let raw = |document: &Document, at: usize| document.originals[&document.paragraphs[at].face].clone();
            let (old, new) = (lines(&raw(&document, at)), lines(&raw(&again, at)));
            let bare = |line: &String| line.trim_end_matches(|c: char| c.is_ascii_digit() || c == '|').to_string();
            let (old, new): (Vec<String>, Vec<String>) = (old.iter().map(bare).filter(|line| !line.is_empty()).collect(), new.iter().map(bare).filter(|line| !line.is_empty()).collect());
            all += old.len();
            same += old.iter().filter(|line| new.contains(line)).count();
            println!("{name}: list down to {:?} {:?}, {} lines, {} now{}", document.paragraphs[at].kind, document.paragraphs[at].text(), old.len(), new.len(), if old == new { "" } else { ", OTHERS" });
            if old != new {
                for line in old.iter().filter(|line| !new.contains(line)).take(6) { println!("    - {line}"); }
                for line in new.iter().filter(|line| !old.contains(line)).take(6) { println!("    + {line}"); }
            }
        }
    }
    println!("{lists} lists, {kept} kept; {same} of {all} lines again");
}
fn with_source(document: &Document, bytes: &[u8]) -> Document { let mut document = document.clone(); document.source.package = bytes.to_vec(); document }

/// A paragraph of a style with these runs.
fn styled(style: &str, runs: &str) -> String { format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>{runs}</w:p>") }
fn run(words: &str) -> String { format!("<w:r><w:t xml:space=\"preserve\">{words}</w:t></w:r>") }
fn field(what: &str) -> String { format!("<w:r><w:fldChar w:fldCharType=\"{what}\"/></w:r>") }
fn says(words: &str) -> String { format!("<w:r><w:instrText xml:space=\"preserve\">{words}</w:instrText></w:r>") }
/// A heading with a place.
fn heading(level: u8, place: &str, words: &str) -> String { styled(&format!("Heading{level}"), &format!("<w:bookmarkStart w:id=\"{}\" w:name=\"{place}\"/>{}<w:bookmarkEnd w:id=\"{}\"/>", place.len(), run(words), place.len())) }
/// A line as Word writes it, with something before it and after it.
fn line(level: u8, place: &str, words: &str, page: usize, before: &str, after: &str) -> String {
    let own = format!("<w:pPr><w:pStyle w:val=\"TOC{level}\"/><w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"9350\"/></w:tabs><w:rPr><w:noProof/></w:rPr></w:pPr>");
    let rest = [field("begin"), says(&format!(" PAGEREF {place} \\h ")), field("separate"), run(&page.to_string()), field("end")].concat();
    format!("<w:p>{own}{before}<w:hyperlink w:anchor=\"{place}\" w:history=\"1\"><w:r><w:rPr><w:rStyle w:val=\"Hyperlink\"/><w:noProof/></w:rPr><w:t>{words}</w:t></w:r><w:r><w:tab/></w:r>{rest}</w:hyperlink>{after}</w:p>")
}
fn begins(what: &str) -> String { [field("begin"), says(what), field("separate")].concat() }
/// A list in a control, as Word puts it in, with its title.
fn gallery(title: &str, what: &str, lines: &str) -> String { format!("<w:sdt><w:sdtPr><w:id w:val=\"7\"/><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtEndPr/><w:sdtContent>{title}{}{}</w:sdtContent></w:sdt>", lines.replacen("BEGIN", &begins(what), 1), format!("<w:p>{}</w:p>", field("end"))) }
const USUAL: &str = " TOC \\o \"1-3\" \\h \\z \\u ";

/// A text with a list of its two headings, and what is below.
fn text(what: &str) -> String {
    let lines = [line(1, "_Toc1", "One", 1, "BEGIN", ""), line(2, "_Toc22", "Two", 4, "", "")].concat();
    [gallery(&styled("TOCHeading", &run("What is here")), what, &lines), heading(1, "_Toc1", "One"), styled("Normal", &run("Words.")), heading(2, "_Toc22", "Two"), styled("Normal", &run("More words."))].concat()
}
/// The lists a document has, as their levels and titles.
fn titles(document: &Document) -> Vec<(u8, String)> { document.paragraphs.iter().filter_map(|p| if let Kind::Contents(levels) = p.kind { Some((levels, p.text().into())) } else { None }).collect() }
fn body(bytes: &[u8]) -> String { let text = part(bytes, "word/document.xml"); text[text.find("<w:body>").unwrap() + 8..text.rfind("<w:sectPr").unwrap()].into() }
/// The words of a paragraph changed as the editor does it.
fn renamed(document: &mut Document, from: &str, to: &str) { let p = document.paragraphs.iter_mut().find(|p| p.text() == from || p.text().trim_matches(OBJECT) == from).unwrap(); let mut rich = Rich::default(); rich.push(to, Look::default()); (p.rich, p.origin) = (rich, None); }
/// Written with the headings on the second page and those after it.
fn paged(document: &Document) -> Vec<u8> {
    let written = docx::write(document, None, NONE, &|document| (0..crate::contents::heads(document).len()).map(|nth| Some(crate::ends::Folio::of(nth + 2))).collect()).unwrap();
    assert_eq!(written.lost, None);
    written.bytes
}
/// What the list of a text is, up to where the headings of it begin.
fn list(bytes: &[u8]) -> String { let body = body(bytes); body[..body.find("<w:pStyle w:val=\"Heading").map_or(body.len(), |at| body[..at].rfind("<w:p>").unwrap())].into() }

#[test]
fn a_list_stays_while_its_headings_do() {
    for what in [USUAL, " TOC \\o &quot;1-2&quot; \\h ", "TOC \\u \\h \\* MERGEFORMAT"] {
        let bytes = holding(&text(what));
        let mut document = opened(&bytes).unwrap();
        let levels = if what == USUAL { 3 } else if what.contains("1-2") { 2 } else { 6 };
        assert_eq!(titles(&document), [(levels, String::from("What is here"))], "{what}");
        assert_eq!(body(&paged(&document)), body(&bytes));
        // Other words of the text are not its own.
        renamed(&mut document, "Words.", "Other words.");
        let changed = paged(&document);
        assert_eq!(list(&changed), list(&bytes));
        assert!(body(&changed).contains("Other words."));
    }
}

#[test]
fn a_heading_that_changed_is_in_its_list() {
    let bytes = holding(&text(USUAL));
    let mut document = opened(&bytes).unwrap();
    let two = document.paragraphs.iter().position(|p| p.text().contains("Two")).unwrap();
    document.paragraphs[two].rich = { let mut rich = document.paragraphs[two].rich.clone(); rich.push(" & more", Look::default()); rich };
    document.paragraphs[two].origin = None;
    let written = paged(&document);
    // Every line is said again, as the ones of the file are, with the pages of now.
    assert_eq!(lines(&list(&written)), ["What is here", "One|2", "Two & more|3"]);
    let now = list(&written);
    assert!(now.starts_with(&list(&bytes)[..list(&bytes).find("<w:p>").unwrap()]), "{now}");
    assert_eq!((now.matches("w:anchor=\"_Toc1\"").count(), now.matches("w:anchor=\"_Toc22\"").count(), now.matches("PAGEREF _Toc22 \\h").count()), (1, 1, 1));
    assert_eq!((now.matches("<w:rStyle w:val=\"Hyperlink\"/>").count(), now.matches("w:pos=\"9350\"").count(), now.matches("\"begin\"").count(), now.matches("\"end\"").count()), (2, 2, 3, 3));
    // Saved again nothing of it is another one.
    let again = opened(&written).unwrap();
    assert_eq!(titles(&again), [(3, String::from("What is here"))]);
    assert_eq!(body(&paged(&again)), body(&written));
}

#[test]
fn the_title_and_the_levels_of_a_list_change() {
    let bytes = holding(&text(USUAL));
    let mut document = opened(&bytes).unwrap();
    renamed(&mut document, "What is here", "In this text");
    let written = paged(&document);
    assert_eq!(lines(&list(&written)), ["In this text", "One|1", "Two|4"]);
    // Down to the first level alone.
    let at = document.paragraphs.iter().position(|p| matches!(p.kind, Kind::Contents(_))).unwrap();
    (document.paragraphs[at].kind, document.paragraphs[at].origin) = (Kind::Contents(1), None);
    let written = paged(&document);
    assert_eq!(lines(&list(&written)), ["In this text", "One|2"]);
    assert!(list(&written).contains(" TOC \\o &quot;1-1&quot; \\h \\z \\u ") || list(&written).contains(" TOC \\o \"1-1\" \\h \\z \\u "), "{}", list(&written));
    assert_eq!(titles(&opened(&written).unwrap()), [(1, String::from("In this text"))]);
    // Without words it has no title, neither the old one.
    let mut document = opened(&bytes).unwrap();
    renamed(&mut document, "What is here", "");
    let written = paged(&document);
    assert_eq!(lines(&list(&written)), ["One|1", "Two|4"]);
    assert_eq!(titles(&opened(&written).unwrap()), [(3, String::new())]);
    // And then gets one again.
    let mut document = opened(&written).unwrap();
    let at = document.paragraphs.iter().position(|p| matches!(p.kind, Kind::Contents(_))).unwrap();
    document.paragraphs[at].rich.push("Again", Look::default());
    document.paragraphs[at].origin = None;
    assert_eq!(lines(&list(&paged(&document))), ["Again", "One|1", "Two|4"]);
}

#[test]
fn a_list_without_a_control_is_known() {
    // The field alone, its end behind the last line, with no title.
    let bare = [line(1, "_Toc1", "One", 1, &begins(USUAL), ""), line(1, "_Toc22", "Two", 4, "", &field("end")), heading(1, "_Toc1", "One"), heading(1, "_Toc22", "Two")].concat();
    let bytes = holding(&bare);
    let mut document = opened(&bytes).unwrap();
    assert_eq!(titles(&document), [(3, String::new())]);
    assert_eq!(body(&paged(&document)), bare);
    let two = document.paragraphs.iter().position(|p| p.text().contains("Two")).unwrap();
    document.paragraphs.remove(two);
    let written = paged(&document);
    assert_eq!(lines(&list(&written)), ["One|2"]);
    assert!(!list(&written).contains("<w:sdt>"));
    // A page begins with it.
    let at = document.paragraphs.iter().position(|p| matches!(p.kind, Kind::Contents(_))).unwrap();
    (document.paragraphs[at].page, document.paragraphs[at].origin) = (Opens::page(), None);
    let written = paged(&document);
    assert_eq!(list(&written).matches("<w:pageBreakBefore/>").count(), 1);
    assert!(opened(&written).unwrap().paragraphs[at].page.on());
}

#[test]
fn lists_of_another_make_stay_as_they_are() {
    // Of captions, of styles by name, of a part of the text, from the second level on, and one whose field is not done.
    for what in [" TOC \\c &quot;Figure&quot; \\h ", " TOC \\t &quot;Mine,1&quot; ", " TOC \\b part ", " TOC \\o &quot;2-3&quot; ", " TOC \\n 2-2 \\o &quot;1-3&quot; "] {
        let bytes = holding(&text(what));
        let mut document = opened(&bytes).unwrap();
        assert!(titles(&document).is_empty(), "{what}");
        assert!(document.things.iter().any(|thing| matches!(thing, Thing::Kept(kept) if kept.what == "contents")));
        renamed(&mut document, "Two", "Three");
        assert_eq!(list(&paged(&document)), list(&bytes));
    }
}

#[test]
fn a_new_list_has_its_lines() {
    let mut document = crate::blocks::read("---\nwrite: 2\n---\n\n{.contents levels=2}\nContents\n\n# First\n\nWords.\n\n## 1.1\tInner *one*\n\n### Deep\n\n| a |\n| --- |\n| b |\n").unwrap();
    // A heading in a cell is in the list, and has no place that leads to it.
    if let Some(cell) = document.paragraphs.iter_mut().find(|p| p.text() == "b") { cell.kind = Kind::Heading(1); }
    let written = paged(&document);
    let now = list(&written);
    assert_eq!(lines(&now), ["Contents", "First|2", "1.1|Inner one|3", "b|5"]);
    assert!(now.starts_with("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/>"), "{now}");
    let (text, styles) = (body(&written), part(&written, "word/styles.xml"));
    for place in ["_Toc100000001", "_Toc100000002"] { assert_eq!((now.matches(&format!("w:anchor=\"{place}\"")).count(), text.matches(&format!("w:name=\"{place}\"")).count()), (1, 1), "{place}"); }
    assert_eq!(now.matches("w:anchor=").count(), 2);
    for style in ["TOC Heading", "toc 1", "toc 2"] { assert!(styles.contains(&format!("<w:name w:val=\"{style}\"/>")), "{style}"); }
    let again = opened(&written).unwrap();
    assert_eq!(titles(&again), [(2, String::from("Contents"))]);
    assert_eq!(body(&paged(&again)), text);
    // Where nobody knows the pages the lines have none.
    assert_eq!(lines(&list(&made(&document).bytes)), ["Contents", "First|", "1.1|Inner one|", "b|"]);
}

#[test]
fn a_line_has_the_number_of_its_heading() {
    let empty = made(&crate::blocks::read("1. a\n   1. b\n").unwrap()).bytes;
    let numbering = part(&empty, "word/numbering.xml");
    let id = |name: &str| { let at = numbering.find(name).unwrap() + name.len(); numbering[at..at + numbering[at..].find('"').unwrap()].to_string() };
    // The text's own numbers in a list of two levels.
    let (all, list_of) = (id("<w:abstractNum w:abstractNumId=\""), id("<w:num w:numId=\""));
    let level = |nth: u8, text: &str| format!("<w:lvl w:ilvl=\"{nth}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/></w:lvl>");
    let mine = format!("{}<w:abstractNum w:abstractNumId=\"{all}\">{}{}</w:abstractNum><w:num w:numId=\"{list_of}\"><w:abstractNumId w:val=\"{all}\"/></w:num></w:numbering>", &numbering[..numbering.find("<w:abstractNum ").unwrap()], level(0, "%1."), level(1, "%1.%2"));
    let numbered = |nth: u8, words: &str| format!("<w:p><w:pPr><w:pStyle w:val=\"Heading{}\"/><w:numPr><w:ilvl w:val=\"{nth}\"/><w:numId w:val=\"{list_of}\"/></w:numPr></w:pPr>{}</w:p>", nth + 1, run(words));
    let text = [styled("Normal", &run("x")), numbered(0, "One"), numbered(1, "Inner"), numbered(1, "Other"), numbered(0, "Two")].concat();
    let document = part(&empty, "word/document.xml");
    let bytes = with(&empty, &[("word/document.xml", &[&document[..document.find("<w:body>").unwrap() + 8], text.as_str(), &document[document.rfind("<w:sectPr").unwrap()..]].concat()), ("word/numbering.xml", &mine)]);
    let mut document = opened(&bytes).unwrap();
    document.paragraphs.insert(0, Paragraph { kind: Kind::Contents(2), ..Paragraph::default() });
    let written = paged(&document);
    assert_eq!(lines(&list(&written))[..4], ["1.|One|2", "1.1|Inner|3", "1.2|Other|4", "2.|Two|5"]);
}
