//! Lists of contents in `.odt` files (258-APP-0367), for tests/write_odt_host.rs.
use super::*;

/// The paragraphs of a list in a text, each as its words with what stands for tabs.
fn lines(raw: &str) -> Vec<String> {
    let body = &raw[raw.find("</text:index-title>").or(raw.find("<text:index-body>")).unwrap()..];
    body.split("</text:p>").map(|line| {
        let (mut words, mut rest) = (String::new(), line.rsplit_once("<text:p").map_or("", |(_, rest)| rest));
        rest = rest.split_once('>').map_or("", |(_, rest)| rest);
        while let Some(at) = rest.find('<') {
            mind::xml::unescape(&rest[..at], &mut words);
            let end = at + rest[at..].find('>').unwrap() + 1;
            if rest[at..end].starts_with("<text:tab") { words.push('|'); }
            if rest[at..end].starts_with("<text:s/") { words.push(' '); }
            rest = &rest[end..];
        }
        words + rest
    }).filter(|line| !line.is_empty()).collect()
}

/// MIND_LIST: files. What lists they have; each list is made again from its headings and compared with what the file has.
#[test]
#[ignore]
fn lists_of_real_files() {
    let (mut lists, mut kept, mut same, mut all) = (0, 0, 0, 0);
    for path in std::fs::read_to_string(std::env::var("MIND_LIST").expect("MIND_LIST")).unwrap().lines() {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let Ok(document) = opened(&bytes) else { continue };
        let name = path.rsplit('/').next().unwrap();
        for thing in &document.things { if let Thing::Kept(one) = thing { if one.what == "contents" { kept += 1; println!("{name}: kept"); } } }
        let there: Vec<usize> = (0..document.paragraphs.len()).filter(|&at| matches!(document.paragraphs[at].kind, Kind::Contents(_))).collect();
        if there.is_empty() { continue; }
        let left = odt::write(&document, None, NONE, NOWHERE).unwrap();
        assert!(left.lost.is_none() && left.bytes.len() > 0 && odt::read(&left.bytes).unwrap().source.text == document.source.text, "{name}: changed");
        let mut anew = document.clone();
        anew.source.heads = Default::default();
        let written = odt::write(&anew, None, NONE, NOWHERE).unwrap();
        if written.lost.is_some() { println!("{name}: LOST {:?}", written.lost); }
        if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{name}"), &written.bytes).unwrap(); }
        let again = odt::read(&written.bytes).unwrap();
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

const LINK: &str = "<text:index-entry-link-start text:style-name=\"Index_20_Link\"/>";
const REST: &str = "<text:index-entry-text/><text:index-entry-tab-stop style:type=\"right\" style:leader-char=\".\"/><text:index-entry-page-number/>";
/// What LibreOffice says a list is made of; `own`: more of its source.
fn source(own: &str, entry: &str) -> String {
    let levels: String = (1..=3).map(|level| format!("<text:table-of-content-entry-template text:outline-level=\"{level}\" text:style-name=\"Contents_20_{level}\">{entry}</text:table-of-content-entry-template>")).collect();
    format!("<text:table-of-content-source {own}><text:index-title-template text:style-name=\"Contents_20_Heading\">What is here</text:index-title-template>{levels}</text:table-of-content-source>")
}
fn title(words: &str) -> String { format!("<text:index-title text:style-name=\"Sect1\" text:name=\"Here1_Head\"><text:p text:style-name=\"Contents_20_Heading\">{words}</text:p></text:index-title>") }
fn line(level: u8, place: &str, words: &str, page: usize) -> String { format!("<text:p text:style-name=\"P{level}\"><text:a xlink:type=\"simple\" xlink:href=\"#{place}\" text:style-name=\"Index_20_Link\" text:visited-style-name=\"Index_20_Link\">{words}<text:tab/>{page}</text:a></text:p>") }
fn whole(source: &str, title: &str, lines: &str) -> String { format!("<text:table-of-content text:style-name=\"Sect1\" text:protected=\"true\" text:name=\"Here1\">{source}<text:index-body>{title}{lines}</text:index-body></text:table-of-content>") }
fn heading(level: u8, place: &str, words: &str) -> String { format!("<text:h text:style-name=\"Heading_20_{level}\" text:outline-level=\"{level}\"><text:bookmark-start text:name=\"{place}\"/>{words}<text:bookmark-end text:name=\"{place}\"/></text:h>") }
/// A file of two headings with a list of them.
fn holds(list: &str) -> Vec<u8> {
    let bytes = holding(&[list, &heading(1, "__RefHeading___Toc1", "One"), "<text:p>Words.</text:p>", &heading(2, "__RefHeading___Toc2", "Two"), "<text:p>More words.</text:p>"].concat());
    let rows: String = (1..=2).map(|level| format!("<style:style style:name=\"P{level}\" style:family=\"paragraph\" style:parent-style-name=\"Contents_20_{level}\"><style:paragraph-properties><style:tab-stops><style:tab-stop style:position=\"17cm\" style:type=\"right\" style:leader-style=\"dotted\" style:leader-text=\".\"/></style:tab-stops></style:paragraph-properties></style:style>")).collect();
    let content = part(&bytes, "content.xml");
    let content = if content.contains("<office:automatic-styles/>") { content.replace("<office:automatic-styles/>", &format!("<office:automatic-styles>{rows}</office:automatic-styles>")) } else { content.replace("</office:automatic-styles>", &format!("{rows}</office:automatic-styles>")) };
    let styles = part(&bytes, "styles.xml");
    let named: String = (1..=3).map(|level| format!("<style:style style:name=\"Contents_20_{level}\" style:display-name=\"Contents {level}\" style:family=\"paragraph\"/>")).chain(["<style:style style:name=\"Contents_20_Heading\" style:display-name=\"Contents Heading\" style:family=\"paragraph\"/>".into(), "<style:style style:name=\"Index_20_Link\" style:display-name=\"Index Link\" style:family=\"text\"/>".into()]).collect();
    with(&bytes, &[("content.xml", &content), ("styles.xml", &styles.replacen("</office:styles>", &format!("{named}</office:styles>"), 1))])
}
fn usual() -> String { whole(&source("text:outline-level=\"3\"", &[LINK, "<text:index-entry-chapter/>", REST, "<text:index-entry-link-end/>"].concat()), &title("What is here"), &[line(1, "__RefHeading___Toc1", "One", 1), line(2, "__RefHeading___Toc2", "Two", 4)].concat()) }

/// The lists a document has, as their levels and titles.
fn titles(document: &Document) -> Vec<(u8, String)> { document.paragraphs.iter().filter_map(|p| if let Kind::Contents(levels) = p.kind { Some((levels, p.text().into())) } else { None }).collect() }
fn body(bytes: &[u8]) -> String { let text = part(bytes, "content.xml"); let from = text.find("<office:text").unwrap(); text[from + text[from..].find('>').unwrap() + 1..text.find("</office:text>").unwrap()].into() }
/// The list of a text.
fn list(bytes: &[u8]) -> String { let body = body(bytes); let end = "</text:table-of-content>"; body[body.find("<text:table-of-content ").unwrap()..body.find(end).unwrap() + end.len()].into() }
fn renamed(document: &mut Document, from: &str, to: &str) { let p = document.paragraphs.iter_mut().find(|p| p.text().trim_matches(OBJECT) == from).unwrap(); let look = p.rich.runs.iter().map(|run| run.look).find(|look| look.object == 0).unwrap(); let mut rich = Rich::default(); rich.push(to, look); (p.rich, p.origin) = (rich, None); }
/// Written with the headings on the second page and those after it.
fn paged(document: &Document) -> Vec<u8> {
    let written = odt::write(document, None, NONE, &|document| (0..crate::contents::heads(document).len()).map(|nth| Some(crate::ends::Folio::of(nth + 2))).collect()).unwrap();
    assert_eq!(written.lost, None);
    written.bytes
}
fn at(document: &Document) -> usize { document.paragraphs.iter().position(|p| matches!(p.kind, Kind::Contents(_))).unwrap() }

#[test]
fn a_list_stays_while_its_headings_do() {
    let bytes = holds(&usual());
    let mut document = opened(&bytes).unwrap();
    assert_eq!(titles(&document), [(3, String::from("What is here"))]);
    assert_eq!(part(&paged(&document), "content.xml"), part(&bytes, "content.xml"));
    renamed(&mut document, "Words.", "Other words.");
    let changed = paged(&document);
    assert_eq!(list(&changed), usual());
    assert!(body(&changed).contains("Other words."));
}

#[test]
fn a_heading_that_changed_is_in_its_list() {
    let mut document = opened(&holds(&usual())).unwrap();
    let two = document.paragraphs.iter().position(|p| p.text().contains("Two")).unwrap();
    document.paragraphs[two].rich.push(" & more", Look::default());
    document.paragraphs[two].origin = None;
    let written = paged(&document);
    assert_eq!(list(&written), usual().replace("One<text:tab/>1", "One<text:tab/>2").replace("Two<text:tab/>4", "Two &amp; more<text:tab/>3"));
    let again = opened(&written).unwrap();
    assert_eq!(titles(&again), [(3, String::from("What is here"))]);
    assert_eq!(part(&paged(&again), "content.xml"), part(&written, "content.xml"));
}

#[test]
fn the_title_and_the_levels_of_a_list_change() {
    let mut document = opened(&holds(&usual())).unwrap();
    renamed(&mut document, "What is here", "In < this text");
    let written = paged(&document);
    assert_eq!(list(&written), usual().replace("What is here<", "In &lt; this text<"));
    let nth = at(&document);
    (document.paragraphs[nth].kind, document.paragraphs[nth].origin) = (Kind::Contents(1), None);
    let written = paged(&document);
    assert_eq!(lines(&list(&written)), ["One|2"]);
    assert!(list(&written).contains("<text:table-of-content-source text:outline-level=\"1\">"));
    assert_eq!(titles(&opened(&written).unwrap()), [(1, String::from("In < this text"))]);
    // Without words it has no title, neither the old one.
    let mut document = opened(&holds(&usual())).unwrap();
    renamed(&mut document, "What is here", "");
    let written = paged(&document);
    assert!(!list(&written).contains("index-title>") && !list(&written).contains("What is here"), "{}", list(&written));
    assert_eq!((titles(&opened(&written).unwrap()), lines(&list(&written))), (vec![(3, String::new())], vec!["One|1".into(), "Two|4".into()]));
    // And then gets one again.
    let mut document = opened(&written).unwrap();
    let nth = at(&document);
    document.paragraphs[nth].rich.push("Again", Look::default());
    document.paragraphs[nth].origin = None;
    let written = paged(&document);
    assert!(list(&written).contains("<text:index-title text:name=\"Here1_Head\"><text:p ") && list(&written).contains(">Again</text:"), "{}", list(&written));
    assert_eq!((titles(&opened(&written).unwrap()), lines(&list(&written))), (vec![(3, String::from("Again"))], vec!["One|1".into(), "Two|4".into()]));
}

#[test]
fn a_list_without_a_title_begins_a_page() {
    let bytes = holds(&whole(&source("text:outline-level=\"2\"", REST), "", &[line(1, "__RefHeading___Toc1", "One", 1), line(2, "__RefHeading___Toc2", "Two", 4)].concat()));
    let mut document = opened(&bytes).unwrap();
    assert_eq!(titles(&document), [(2, String::new())]);
    assert_eq!(body(&paged(&document)), body(&bytes));
    let nth = at(&document);
    (document.paragraphs[nth].page, document.paragraphs[nth].origin) = (Opens::page(), None);
    let written = paged(&document);
    let again = opened(&written).unwrap();
    assert!(again.paragraphs[nth].page.on());
    // Of its lines only the first one has another style.
    assert_eq!(lines(&list(&written)), ["One|1", "Two|4"]);
    assert!(list(&written).contains("text:style-name=\"P2\"") && !list(&written).contains("text:style-name=\"P1\""));
    // The lines as this list says that they are made: without links.
    let mut document = again;
    renamed(&mut document, "One", "Other");
    let written = paged(&document);
    assert_eq!(lines(&list(&written)), ["Other|2", "Two|3"]);
    assert!(!list(&written).contains("<text:a ") && opened(&written).unwrap().paragraphs[nth].page.on());
}

#[test]
fn lists_of_another_make_stay_as_they_are() {
    let entry = [LINK, REST, "<text:index-entry-link-end/>"].concat();
    let lines = [line(1, "__RefHeading___Toc1", "One", 1), line(2, "__RefHeading___Toc2", "Two", 4)].concat();
    for all in [
        whole(&source("text:outline-level=\"3\" text:index-scope=\"chapter\"", &entry), &title("What is here"), &lines),
        whole(&source("text:outline-level=\"3\" text:use-outline-level=\"false\"", &entry), &title("What is here"), &lines),
        whole(&source("text:outline-level=\"3\" text:use-index-source-styles=\"true\"", &entry), &title("What is here"), &lines),
        whole(&source("text:outline-level=\"3\"", &entry), &title("What is here"), &(lines.clone() + "<text:section text:name=\"s\"><text:p>x</text:p></text:section>")),
        whole(&source("text:outline-level=\"3\"", &entry), &title("What is here"), &lines).replace("table-of-content", "user-index"),
    ] {
        let mut document = opened(&holds(&all)).unwrap();
        assert!(titles(&document).is_empty(), "{all}");
        renamed(&mut document, "Two", "Three");
        assert!(body(&paged(&document)).starts_with(&all));
    }
}

#[test]
fn a_new_list_has_its_lines() {
    let mut document = crate::blocks::read("---\nwrite: 2\n---\n\n{.contents levels=2}\nContents\n\n# First\n\nWords.\n\n## 1.1\tInner *one*\n\n### Deep\n\n| a |\n| --- |\n| b |\n").unwrap();
    // A heading in a cell is in the list, and has no place that leads to it.
    if let Some(cell) = document.paragraphs.iter_mut().find(|p| p.text() == "b") { cell.kind = Kind::Heading(1); }
    let written = paged(&document);
    let now = list(&written);
    assert_eq!(lines(&now), ["First|2", "1.1 Inner one|3", "b|5"]);
    let (text, styles) = (body(&written), part(&written, "styles.xml"));
    for place in ["_Toc100000001", "_Toc100000002"] { assert_eq!((now.matches(&format!("xlink:href=\"#{place}\"")).count(), text.matches(&format!("text:name=\"{place}\"")).count()), (1, 1), "{place}"); }
    assert_eq!(now.matches("<text:a ").count(), 2);
    for style in ["Contents_20_Heading", "Contents_20_1", "Contents_20_2", "Index_20_Link"] { assert!(styles.contains(&format!("style:name=\"{style}\"")), "{style}"); }
    let again = opened(&written).unwrap();
    assert_eq!(titles(&again), [(2, String::from("Contents"))]);
    assert_eq!(part(&paged(&again), "content.xml"), part(&written, "content.xml"));
    // Two of them have names of their own.
    let mut two = again.clone();
    let mut other = document.paragraphs[0].clone();
    other.face = 0;
    two.paragraphs.push(other);
    let text = body(&paged(&two));
    for name in ["Table of Contents1", "Table of Contents2"] { assert_eq!(text.matches(&format!("text:name=\"{name}\"")).count(), 1, "{name}"); }
    // Where nobody knows the pages the lines have none.
    assert_eq!(lines(&list(&odt::write(&document, None, NONE, NOWHERE).unwrap().bytes)), ["First|", "1.1 Inner one|", "b|"]);
}

#[test]
fn a_line_has_the_number_of_its_heading() {
    let bytes = holds(&usual());
    let styles = part(&bytes, "styles.xml");
    let (from, to) = (styles.find("<text:outline-style").unwrap(), styles.find("</text:outline-style>").unwrap());
    let level = |nth: u8, own: &str| format!("<text:outline-level-style text:level=\"{nth}\" {own}/>");
    let outline = |second: &str| format!("<text:outline-style style:name=\"Outline\">{}{}", level(1, "style:num-format=\"I\" style:num-suffix=\".\""), level(2, second));
    let made = |outline: &str, more: &str| {
        let content = part(&bytes, "content.xml").replace("</office:text>", &format!("{more}</office:text>"));
        let mut document = opened(&with(&bytes, &[("styles.xml", &[&styles[..from], outline, &styles[to..]].concat()), ("content.xml", &content)])).unwrap();
        renamed(&mut document, "More words.", "Even more.");
        document.source.heads = Default::default();
        lines(&list(&paged(&document)))
    };
    // What a heading says of its own number stays with it, and is said once.
    let own = "<text:h text:style-name=\"Heading_20_1\" text:outline-level=\"1\" text:restart-numbering=\"true\" text:start-value=\"7\">Seven</text:h><text:h text:style-name=\"Heading_20_1\" text:outline-level=\"1\" text:is-list-header=\"true\">None</text:h>";
    let mut document = opened(&holding(own)).unwrap();
    for p in &mut document.paragraphs { p.rich.push(" now", Look::default()); p.origin = None; }
    let first = document.paragraphs[0].clone();
    document.paragraphs.insert(1, first);
    let text = body(&paged(&document));
    assert_eq!((text.matches("text:restart-numbering=\"true\" text:start-value=\"7\"").count(), text.matches(">Seven now<").count(), text.matches("text:is-list-header=\"true\">None now<").count()), (1, 2, 1), "{text}");
    let more = [heading(2, "a", "Three"), "<text:h text:outline-level=\"1\" text:is-list-header=\"true\">None</text:h>".into(), heading(1, "b", "Four"), heading(2, "c", "Five")].concat();
    assert_eq!(made(&outline("style:num-format=\"1\" style:num-prefix=\"(\" style:num-suffix=\")\" text:display-levels=\"2\""), &more), ["I. One|2", "(I.1) Two|3", "(I.2) Three|4", "None|5", "II. Four|6", "(II.1) Five|7"]);
    // Numbers of lists that headings stand in, one of which goes on.
    let list = |own: &str, inner: &str| format!("<text:list text:style-name=\"L9\"{own}><text:list-item>{inner}</text:list-item></text:list>");
    let numbers = "<text:list-style style:name=\"L9\"><text:list-level-style-number text:level=\"1\" style:num-format=\"a\" style:num-suffix=\")\" text:start-value=\"3\"/></text:list-style>";
    let bytes = { let content = part(&bytes, "content.xml").replace("</office:automatic-styles>", &format!("{numbers}</office:automatic-styles>")); with(&bytes, &[("content.xml", &content)]) };
    let content = part(&bytes, "content.xml").replace("</office:text>", &format!("{}{}{}</office:text>", list("", &heading(1, "a", "Three")), list(" text:continue-numbering=\"true\"", &heading(1, "b", "Four")), list("", &heading(1, "c", "Five"))));
    let mut document = opened(&with(&bytes, &[("content.xml", &content)])).unwrap();
    document.source.heads = Default::default();
    let now = self::list(&paged(&document));
    assert_eq!(lines(&now), ["One|2", "Two|3", "c) Three|4", "d) Four|5", "c) Five|6"]);
}
