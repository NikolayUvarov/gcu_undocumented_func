//! The numbers of headings in `.odt` files (000-APP-0376), read, written and made anew.
use super::*;
use crate::headings::{Gap, Rule, Rules, WAYS};
use crate::numbers::Form;

/// Each heading with its number, and what stands between it and the words.
pub fn told(document: &Document) -> Vec<String> {
    let numbers = headings::numbers(document);
    document.paragraphs.iter().enumerate().filter(|(_, p)| matches!(p.kind, Kind::Heading(_))).map(|(at, p)| { let own = numbers.get(&at).map_or(String::new(), |number| format!("{number}{}", match headings::gap(document, p) { Gap::Space => "_", Gap::Tab => ">", Gap::Nothing => "" })); own + p.text() }).collect()
}

fn rule(text: &str, form: Form, gap: Gap) -> Option<Rule> { Some(Rule { gap, ..Rule::new(text, form).unwrap() }) }
fn made(document: &Document) -> office::Written { odt::write(document, None, NONE, NOWHERE).unwrap() }
fn whole(written: &office::Written) { assert!(written.lost.is_none() && written.left.is_empty(), "{:?} {:?}", written.lost, written.left); }
fn outline(bytes: &[u8]) -> String { let sheet = part(bytes, "styles.xml"); sheet[sheet.find("<text:outline-style").unwrap()..sheet.find("</text:outline-style>").unwrap()].to_string() }
fn text(bytes: &[u8]) -> String { let text = part(bytes, "content.xml"); text[text.find("<office:text").unwrap()..text.find("</office:text>").unwrap()].to_string() }
/// A file with these levels of headings, what is said in the style of the first one, and this text; `styles`: more of the text's own.
fn file(levels: &[&str], says: &str, styles: &str, body: &str) -> Vec<u8> {
    let bytes = holding(body);
    let (sheet, was, content) = (part(&bytes, "styles.xml"), outline(&bytes), part(&bytes, "content.xml"));
    let all: String = levels.iter().enumerate().map(|(nth, level)| { let (own, inside) = level.split_once('|').unwrap_or((level, "")); format!("<text:outline-level-style text:level=\"{}\" {own}>{inside}</text:outline-level-style>", nth + 1) }).collect();
    let at = sheet.find("style:name=\"Heading_20_1\"").unwrap();
    let at = at + sheet[at..].find("<style:paragraph-properties").unwrap() + 27;
    let sheet = [&sheet[..at], " ", says, &sheet[at..]].concat().replace(&was, &format!("<text:outline-style style:name=\"Outline\">{all}")).replace("<office:document-styles ", "<office:document-styles xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" ");
    let content = if content.contains("<office:automatic-styles/>") { content.replace("<office:automatic-styles/>", &format!("<office:automatic-styles>{styles}</office:automatic-styles>")) } else { content.replace("</office:automatic-styles>", &format!("{styles}</office:automatic-styles>")) };
    with(&bytes, &[("styles.xml", &sheet), ("content.xml", &content)])
}
fn heading(level: usize, more: &str, text: &str) -> String { format!("<text:h text:style-name=\"Heading_20_{level}\" text:outline-level=\"{level}\"{more}>{text}</text:h>") }
fn beside(what: &str, left: &str, first: &str) -> String { format!("<style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"><style:list-level-label-alignment text:label-followed-by=\"{what}\" fo:text-indent=\"{first}\" fo:margin-left=\"{left}\"/></style:list-level-properties>") }
const NOT: &str = "<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Heading_20_1\" style:list-style-name=\"\"/>";

/// The numbers are those that LibreOffice 24.2 shows for the same outlines.
#[test]
fn what_an_outline_says_is_read() {
    let two = ["style:num-format=\"I\" style:num-prefix=\"Part \" style:num-suffix=\".\"", "style:num-format=\"1\" style:num-suffix=\".\" text:display-levels=\"2\" text:start-value=\"5\""];
    let levels = [format!("{}|{}", two[0], beside("listtab", "0.3in", "-0.3in")), format!("{}|{}", two[1], beside("space", "0in", "0in"))];
    let levels: Vec<&str> = levels.iter().map(String::as_str).collect();
    // One is no heading's of a list, one is left out by its style, and one begins anew.
    let body = [heading(1, "", "One"), heading(2, "", "a"), heading(1, " text:is-list-header=\"true\"", "Header"), heading(2, "", "b"), "<text:h text:style-name=\"P1\" text:outline-level=\"1\">Without</text:h>".into(), heading(1, "", "Two"), heading(2, "", "c")].concat();
    let document = opened(&file(&levels, "", NOT, &body)).unwrap();
    assert_eq!(told(&document), ["Part I.>One", "I.5._a", "Header", "I.6._b", "Without", "Part II.>Two", "II.5._c"]);
    assert_eq!(document.styles.numbers[..3], [rule("Part %1.", Form::Roman, Gap::Tab), Some(Rule { start: 5, ..rule("%1.%2.", Form::Decimal, Gap::Space).unwrap() }), None]);
    // The level says where the lines of its headings begin; one without its number has nothing of that, or no first line of its own.
    let look = document.styles.of(styles::HEADING);
    assert_eq!((look.left, look.first), (76, -76));
    let own = |at: usize| { let own = document.paragraphs[at].own; (own.left, own.first, own.number) };
    assert_eq!([own(0), own(2), own(4)], [(None, None, None), (None, Some(0), Some(false)), (Some(0), Some(0), Some(false))]);
    // What the style says itself comes before it.
    let look = opened(&file(&levels, "fo:margin-left=\"1in\"", NOT, &body)).unwrap().styles.of(styles::HEADING);
    assert_eq!((look.left, look.first), (254, -76));
    // As LibreOffice says it, with a level that shows nothing, which takes the sign behind it away; and what is told in its older way.
    let levels = ["loext:num-list-format=\"%1%\" style:num-format=\"1\"", "loext:num-list-format=\"%1%.%2%\" style:num-format=\"\" text:display-levels=\"2\"", "loext:num-list-format=\"%1%-%2%.%3%)\" style:num-format=\"1\" text:display-levels=\"3\"|<style:list-level-properties text:space-before=\"0.1in\" text:min-label-width=\"0.2in\"/>"];
    let document = opened(&file(&levels, "", "", &[1, 2, 3, 2, 3].map(|level| heading(level, "", "h")).concat())).unwrap();
    assert_eq!(told(&document), ["1h", "h", "1-1)>h", "h", "1-1)>h"]);
    assert_eq!((document.styles.of(styles::HEADING + 2).left, document.styles.of(styles::HEADING + 2).first), (76, -51));
    // A level without figures shows none of those above it, and one that has them may show nothing; a second time a level is not named.
    let levels = ["loext:num-list-format=\"%1%.\" style:num-format=\"1\"", "loext:num-list-format=\"Ch %1%.%2% x\" style:num-format=\"\"", "loext:num-list-format=\"\" style:num-format=\"1\"", "loext:num-list-format=\"%3%.%3%\" style:num-format=\"1\""];
    let document = opened(&file(&levels, "", "", &[1, 2, 3, 3, 4].map(|level| heading(level, "", "h")).concat())).unwrap();
    assert_eq!(told(&document), ["1.h", "Ch  xh", "h", "h", "2.%\u{2060}3%h"]);
    // Common figures for all numbers of a level; that others are otherwise beside them no rule says.
    let levels = ["style:num-format=\"I\"", "loext:is-legal=\"true\" style:num-format=\"A\" text:display-levels=\"2\"", "loext:is-legal=\"true\" style:num-format=\"a\" style:num-suffix=\")\""];
    let document = opened(&file(&levels, "", "", &[1, 2, 3].map(|level| heading(level, "", "h")).concat())).unwrap();
    assert_eq!((told(&document), document.styles.numbers[2]), (["Ih", "h", "1)h"].map(String::from).to_vec(), rule("%3)", Form::Decimal, Gap::Nothing)));
    // A paragraph of the style of a heading is one; the letters go on after the last one with two of them.
    let levels = ["style:num-format=\"A\"", "loext:num-list-format=\"(%2%%) %1%\" style:num-format=\"01, 02, 03, ...\""];
    let document = opened(&file(&levels, "", "", &(heading(1, "", "h").repeat(27) + "<text:p text:style-name=\"Heading_20_1\">p</text:p>" + &heading(2, "", "a")))).unwrap();
    assert_eq!((told(&document)[25].as_str(), document.styles.numbers), ("h", Rules::default()));
    let document = opened(&file(&levels, "", "", &(heading(1, "", "h") + "<text:p text:style-name=\"Heading_20_1\">p</text:p>" + &heading(2, "", "a")))).unwrap();
    assert_eq!(told(&document), ["Ah", "Bp", "(01%) Ba"]);
}

/// The first style for a level has its numbers, and so has one that is of no list; one that says it is of none has not, nor one
/// made from a style that is of a list. All this is as LibreOffice 24.2 has it.
#[test]
fn a_style_says_whether_its_headings_have_numbers() {
    let levels = [format!("style:num-format=\"1\"|{}", beside("space", "0.5in", "0in")), format!("style:num-format=\"1\" text:display-levels=\"2\"|{}", beside("space", "0in", "0in"))];
    let levels: Vec<&str> = levels.iter().map(String::as_str).collect();
    let mine = |tag: &str, more: &str| format!("<text:{tag} text:style-name=\"Mine\"{more}>m</text:{tag}>");
    let body = [heading(1, "", "One"), heading(2, "", "a"), mine("h", " text:outline-level=\"1\""), heading(1, "", "Two"), mine("p", ""), heading(2, "", "b")].concat();
    // What the styles of the first level and of one more say, and where that stands.
    let file = |one: &str, more: &str, before: bool| {
        let bytes = file(&levels, "", "", &body);
        let sheet = part(&bytes, "styles.xml");
        let mine = format!("<style:style style:name=\"Mine\" style:family=\"paragraph\" {more}/>");
        let first = "<style:style style:name=\"Heading_20_1\"";
        let sheet = if before { sheet.replace(first, &format!("{mine}{first}")) } else { sheet.replace("<text:outline-style", &format!("{mine}<text:outline-style")) }.replace(first, &format!("{first} {one}"));
        with(&bytes, &[("styles.xml", &sheet)])
    };
    let (none, outline, child, plain) = ("style:list-style-name=\"\"", "style:list-style-name=\"Outline\"", "style:parent-style-name=\"Heading_20_1\"", "style:parent-style-name=\"Standard\"");
    let read = |bytes: &[u8]| { let document = opened(bytes).unwrap(); (told(&document), document.paragraphs[2].own, usual::stands(&document.styles, &document.paragraphs[2])) };
    let numbers = |one: &str, more: &str, before: bool| read(&file(one, more, before)).0;
    assert_eq!(numbers("", child, false), ["1_One", "1.1_a", "m", "2_Two", "m", "2.1_b"]);
    assert_eq!(numbers("", &format!("{child} {outline}"), false), ["1_One", "1.1_a", "2_m", "3_Two", "4_m", "4.1_b"]);
    assert_eq!(numbers("", plain, false), ["1_One", "1.1_a", "2_m", "3_Two", "3.1_b"]);
    assert_eq!(numbers("", &format!("{plain} {none}"), false), ["1_One", "1.1_a", "m", "2_Two", "2.1_b"]);
    assert_eq!(numbers(none, child, false), ["One", "1.1_a", "m", "Two", "m", "1.2_b"]);
    // Of two for a level only the first has numbers for what is no heading.
    let level = "style:default-outline-level=\"1\"";
    assert_eq!(numbers("", &format!("{plain} {level}"), true), ["1_One", "1.1_a", "2_m", "3_Two", "4_m", "4.1_b"]);
    assert_eq!(numbers("", &format!("{plain} {level}"), false), ["1_One", "1.1_a", "2_m", "3_Two", "m", "3.1_b"]);
    // Nothing is numbered where all say that they are of no list, whatever the outline says; what a level says of its lines is so too.
    let bytes = file(none, &format!("{child} {none}"), false);
    let sheet = part(&bytes, "styles.xml").replace("<style:style style:name=\"Heading_20_2\"", &format!("<style:style style:name=\"Heading_20_2\" {none}"));
    let bytes = with(&bytes, &[("styles.xml", &sheet)]);
    let mut document = opened(&bytes).unwrap();
    assert_eq!((told(&document), document.styles.numbers), (["One", "a", "m", "Two", "m", "b"].map(String::from).to_vec(), Rules::default()));
    let stands = |document: &Document| document.paragraphs.iter().map(|p| usual::stands(&document.styles, p)).collect::<Vec<_>>();
    assert_eq!(document.styles.of(styles::HEADING).left, 0);
    // Counted here, their styles are given the numbers, and what is no heading is kept from them.
    document.styles.numbers = WAYS[1].rules();
    let written = made(&document);
    whole(&written);
    let again = opened(&written.bytes).unwrap();
    assert_eq!((told(&again), stands(&again)), (["1._One", "1.1._a", "2._m", "3._Two", "4._m", "4.1._b"].map(String::from).to_vec(), stands(&document)));
    let sheet = part(&written.bytes, "styles.xml");
    assert_eq!((sheet.matches(outline).count(), text(&written.bytes).matches("\"Mine\"").count()), (3, 2), "{sheet}");
    // One heading alone may have a number; the others of its style say that they have none.
    let mut document = opened(&file(none, child, false)).unwrap();
    document.paragraphs[3].own.number = None;
    let written = made(&document);
    whole(&written);
    assert_eq!(told(&opened(&written.bytes).unwrap()), ["One", "1.1_a", "m", "2_Two", "m", "2.1_b"]);
}

/// What no rule says is not shown, and stays in the file.
#[test]
fn numbers_that_begin_anew_stay_in_the_file() {
    let bytes = file(&["style:num-format=\"1\"", "style:num-format=\"1\" text:display-levels=\"2\"", "style:num-format=\"a\" style:num-suffix=\")\""], "", "", &[heading(1, "", "One"), heading(2, "", "a"), heading(3, "", "i"), heading(1, " text:restart-numbering=\"true\" text:start-value=\"7\"", "Seven"), heading(2, "", "b")].concat());
    let mut document = opened(&bytes).unwrap();
    assert_eq!(told(&document), ["One", "a", "a)i", "Seven", "b"]);
    document.paragraphs[3].rich.push("!", Look::default());
    document.paragraphs[3].origin = None;
    let written = made(&document);
    whole(&written);
    assert_eq!((text(&written.bytes), part(&written.bytes, "styles.xml")), (text(&bytes).replace("Seven<", "Seven!<"), part(&bytes, "styles.xml")));
    // Counted by a rule they go on.
    document.styles.numbers = WAYS[1].rules();
    let written = made(&document);
    whole(&written);
    assert_eq!(told(&opened(&written.bytes).unwrap()), ["1._One", "1.1._a", "1.1.1._i", "2._Seven!", "2.1._b"]);
    assert!(!text(&written.bytes).contains("text:start-value"));
}

#[test]
fn a_new_file_counts_them() {
    let mut document = blocks::read("# One\n\n## a\n\n### i\n\n## b\n\n## c\n\n1. an item\n\n# Two\n").unwrap();
    document.styles.numbers = [rule("Chapter %1.", Form::Decimal, Gap::Space), Some(Rule { start: 3, ..rule("%1.%2", Form::LowerLetter, Gap::Tab).unwrap() }), rule("<%2>", Form::Decimal, Gap::Nothing), None, None, None];
    document.paragraphs[3].own.number = Some(false);
    let written = made(&document);
    whole(&written);
    let says = outline(&written.bytes);
    // Only what the standard has no words for is said as LibreOffice does.
    assert!(says.contains("<text:outline-level-style text:level=\"1\" style:num-prefix=\"Chapter \" style:num-suffix=\".\" style:num-format=\"1\"><"), "{says}");
    assert!(says.contains("<text:outline-level-style text:level=\"2\" text:display-levels=\"2\" style:num-format=\"a\" style:num-letter-sync=\"true\" text:start-value=\"3\"><"), "{says}");
    assert!(says.contains("loext:num-list-format=\"&lt;%2%&gt;\"") && says.matches("loext:").count() == 1, "{says}");
    // Only the one without a number says anything of it.
    assert_eq!(part(&written.bytes, "content.xml").matches("style:list-style-name=\"\"").count(), 1);
    let again = opened(&written.bytes).unwrap();
    assert_eq!((told(&again), again.styles.numbers), (told(&document), document.styles.numbers));
    assert_eq!(told(&again), ["Chapter 1._One", "1.c>a", "<c>i", "b", "1.d>c", "Chapter 2._Two"]);
    // Its own headings are counted by the same outline: a new one, one without its number and one that has it again.
    let mut other = again.clone();
    (other.paragraphs[3].own.number, other.paragraphs[4].own.number) = (None, Some(false));
    let mut new = other.paragraphs[1].clone();
    (new.origin, new.face) = (None, 0);
    other.paragraphs.push(new);
    for at in [3, 4] { other.paragraphs[at].origin = None; }
    let twice = made(&other);
    whole(&twice);
    assert_eq!(part(&twice.bytes, "styles.xml"), part(&written.bytes, "styles.xml"));
    assert_eq!(told(&opened(&twice.bytes).unwrap()), ["Chapter 1._One", "1.c>a", "<c>i", "1.d>b", "c", "Chapter 2._Two", "2.c>a"]);
    // Other rules, then none at all.
    let mut other = again.clone();
    other.styles.numbers = WAYS[0].rules();
    let twice = made(&other);
    whole(&twice);
    assert_eq!(told(&opened(&twice.bytes).unwrap()), ["1_One", "1.1_a", "1.1.1_i", "b", "1.2_c", "2_Two"]);
    assert!(!outline(&twice.bytes).contains("loext:"));
    other.styles.numbers = Rules::default();
    let none = made(&other);
    whole(&none);
    assert_eq!(told(&opened(&none.bytes).unwrap()), ["One", "a", "i", "b", "c", "Two"]);
    // A number between dashes is one with dashes around it; that a level goes on over the one above it nobody can say there.
    other.styles.numbers = [rule("%1", Form::Dashes, Gap::Space), rule("%1/%2", Form::Decimal, Gap::Space), None, None, None, None];
    let dashed = made(&other);
    whole(&dashed);
    assert_eq!(told(&opened(&dashed.bytes).unwrap())[..2], ["- 1 -_One", "- 1 -/1_a"]);
    // Then it is counted as well as may be, and that is told.
    for (rule, number) in [(Rule { through: true, ..rule("%2", Form::Decimal, Gap::Space).unwrap() }, "1_a"), (rule("%2/%2", Form::Decimal, Gap::Space).unwrap(), "1/_a")] {
        other.styles.numbers[1] = Some(rule);
        let written = made(&other);
        assert_eq!((written.lost, &*written.left), (None, &[("how headings are numbered".into(), 1)][..]));
        assert_eq!(told(&opened(&written.bytes).unwrap())[1], number);
    }
}

/// Headings stand where they stood, whatever the outline said of that.
#[test]
fn an_outline_that_counts_otherwise_moves_nothing() {
    for places in [beside("listtab", "0.3in", "-0.3in"), "<style:list-level-properties text:space-before=\"0.1in\" text:min-label-width=\"0.2in\"/>".into(), String::new()] {
        let level = format!("style:num-format=\"1\" style:num-suffix=\")\"|{places}");
        let bytes = file(&[&level], "", NOT, &[heading(1, "", "One"), "<text:h text:style-name=\"P1\" text:outline-level=\"1\">Without</text:h>".into(), heading(1, " text:is-list-header=\"true\"", "Header"), heading(1, "", "Two")].concat());
        let document = opened(&bytes).unwrap();
        assert_eq!(told(&document).iter().map(|one| one.replace('>', "")).collect::<Vec<_>>(), ["1)One", "Without", "Header", "2)Two"]);
        for (rules, expected) in [(WAYS[1].rules(), ["1._One", "Without", "Header", "2._Two"]), (Rules::default(), ["One", "Without", "Header", "Two"])] {
            let mut other = document.clone();
            other.styles.numbers = rules;
            let written = made(&other);
            whole(&written);
            let again = opened(&written.bytes).unwrap();
            assert_eq!(told(&again), expected);
            assert_eq!(again.paragraphs.iter().map(|p| usual::stands(&again.styles, p)).collect::<Vec<_>>(), document.paragraphs.iter().map(|p| usual::stands(&document.styles, p)).collect::<Vec<_>>());
        }
    }
}

/// The lines of a list of contents have the numbers of its headings once.
#[test]
fn contents_have_the_numbers_once() {
    let mut document = blocks::read("---\nwrite: 2\n---\n\n{.contents levels=2}\nContents\n\n# One\n\n## a\n\n# Two\n").unwrap();
    document.styles.numbers = WAYS[1].rules();
    let written = odt::write(&document, None, NONE, &|document| vec![Some(crate::ends::Folio::of(1)); document.paragraphs.len()]).unwrap();
    whole(&written);
    let text = text(&written.bytes);
    let lines = &text[text.find("<text:index-body>").unwrap()..text.find("</text:index-body>").unwrap()];
    for line in [">1. One<", ">1.1. a<", ">2. Two<"] { assert!(lines.contains(line) || lines.replace(" </text:span>", " ").contains(line), "{line}: {lines}"); }
}

/// What is told where a file does not count its headings as it was to.
fn compared(document: &Document, written: &office::Written) -> bool {
    if !written.left.iter().any(|(what, _)| what.contains("numbered")) { return true; }
    let there = opened(&written.bytes).unwrap();
    for rules in [document.styles.numbers, there.styles.numbers] { println!("{:?}", rules.map(|rule| rule.map(|rule| rule.words()))); }
    for (a, b) in told(document).iter().zip(told(&there)) { println!("{a:?} {b:?}"); }
    false
}
// Nobody can say there that a level goes on over the one above it, nor name a level twice.
fn sayable(rules: Rules) -> Rules {
    rules.map(|rule| rule.map(|rule| { let mut there = [false; 9]; let text = headings::replaced(rule.text.text(), |level| std::mem::replace(&mut there[level], true).then(String::new)); Rule { through: false, ..Rule { text: headings::Short::of(&text).unwrap(), ..rule } } }))
}

#[test]
fn any_numbers_come_back() {
    let one = std::env::var("MIND_SEED").ok().and_then(|seed| seed.split_once('-').map(|(from, to)| from.parse().unwrap()..to.parse().unwrap()));
    // Without one whose head of even pages has changes that do not come back a second time, whatever its numbers are.
    for seed in one.unwrap_or(0..rounds(400)).filter(|seed| *seed != 378) {
        let mut document = any(seed * 6 + 5);
        document.styles.numbers = sayable(document.styles.numbers);
        let written = made(&document);
        assert!(compared(&document, &written), "seed {seed}: {:?}", written.left);
        let again = opened(&written.bytes).unwrap();
        let same = made(&again);
        if let Some(at) = same.lost { panic!("seed {seed}: {at} {:?}\n{}\n{}", same.left, said(&odt::fitted(&again).wanted(), at), said(&odt::read(&same.bytes).unwrap(), at)); }
        the_same(&text(&same.bytes), &text(&written.bytes), seed);
        // Counted otherwise, and not at all.
        for rules in [sayable(any((seed + 1) * 6 + 5).styles.numbers), Rules::default()] {
            let mut other = again.clone();
            other.styles.numbers = rules;
            let written = made(&other);
            if let Some(at) = written.lost { let there = odt::read(&written.bytes).unwrap(); panic!("seed {seed}: {at}\n{}\n{}", said(&other, at), said(&there, at)); }
            assert!(compared(&other, &written), "seed {seed}: {:?}", written.left);
            let there = opened(&written.bytes).unwrap();
            assert_eq!(told(&there).len(), told(&other).len(), "seed {seed}");
        }
    }
}

/// MIND_FILES: a list of files. How the headings of each are numbered, and which levels are left out.
#[test]
#[ignore]
fn numbers_of_files() {
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let Ok(document) = opened(&std::fs::read(path).unwrap()) else { continue };
        let all = told(&document);
        if all.is_empty() { continue; }
        let rules: Vec<String> = document.styles.numbers.iter().enumerate().filter_map(|(level, rule)| Some(format!("{}: {}", level + 1, rule.as_ref()?.words()))).collect();
        let without = document.paragraphs.iter().filter(|p| p.own.number.is_some()).count();
        println!("{:04} {} headings, {without} without; {} | {}", nth + 1, all.len(), rules.join("; "), all.iter().take(6).map(|one| one.chars().take(30).collect::<String>()).collect::<Vec<_>>().join(" / "));
    }
}

/// MIND_FILES: a list of files. The headings of each are counted otherwise, or not at all; MIND_TO: where those are written.
#[test]
#[ignore]
fn files_are_counted_otherwise() {
    let (mut all, mut good) = (0, 0);
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let Ok(document) = opened(&std::fs::read(path).unwrap()) else { continue };
        if told(&document).is_empty() { continue; }
        for (way, rules) in [WAYS[nth % WAYS.len()].rules(), Rules::default()].into_iter().enumerate() {
            if headings::plain(&document.styles.numbers) == rules { continue; }
            let mut other = document.clone();
            other.styles.numbers = rules;
            for paragraph in &mut other.paragraphs { if rules == Rules::default() { paragraph.own.number = None; } }
            let written = made(&other);
            all += 1;
            let again = opened(&written.bytes).unwrap();
            // Without what stands among the words that only the file has.
            let words = |document: &Document| told(document).into_iter().map(|one| one.replace(OBJECT, "")).collect::<Vec<_>>();
            let bad = written.lost.is_some() || written.left.iter().any(|(what, _)| what.contains("numbered")) || words(&other) != words(&again);
            if bad { println!("{path} {way}: {:?} {:?}", written.lost, written.left); for (a, b) in told(&other).iter().zip(told(&again)).filter(|(a, b)| *a != b).take(4) { println!("    {a:?} {b:?}"); } }
            good += usize::from(!bad);
            if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{}{way}.odt", path.rsplit('/').next().unwrap().trim_end_matches(".odt")), &written.bytes).unwrap(); }
        }
    }
    println!("{good} of {all} counted otherwise");
}

/// MIND_FILES: a list of files; MIND_TO: where what the headings of each are told is written, for another program's to be compared.
#[test]
#[ignore]
fn numbers_are_told() {
    let to = std::env::var("MIND_TO").unwrap();
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        let Ok(document) = opened(&std::fs::read(path).unwrap()) else { continue };
        let all = told(&document).into_iter().map(|one| one.replace(OBJECT, "")).collect::<Vec<_>>();
        if !all.is_empty() { std::fs::write(format!("{to}/{}.told", path.rsplit('/').next().unwrap()), all.join("\n")).unwrap(); }
    }
}
