//! The numbers of headings in `.docx` files (000-APP-0376), read, written and made anew.
use super::*;
use crate::headings::{Gap, Rule, Rules, WAYS};
use crate::numbers::Form;

/// Each heading with its number, and what stands between it and the words.
pub fn told(document: &Document) -> Vec<String> {
    let numbers = headings::numbers(document);
    document.paragraphs.iter().enumerate().filter(|(_, p)| matches!(p.kind, Kind::Heading(_))).map(|(at, p)| { let own = numbers.get(&at).map_or(String::new(), |number| format!("{number}{}", match headings::gap(document, p) { Gap::Space => "_", Gap::Tab => ">", Gap::Nothing => "" })); own + p.text() }).collect()
}

/// A file with these lists, styles and paragraphs.
fn listing(numbering: &str, styles: &[(&str, &str)], body: &str) -> Vec<u8> {
    // Any numbered text gets the part of lists.
    let bytes = made(&blocks::read("1. a\n\n# h\n\n## h\n\n### h\n").unwrap()).bytes;
    let old = part(&bytes, "word/document.xml");
    let mut sheet = part(&bytes, "word/styles.xml");
    for (id, says) in styles { let at = sheet.find(&format!("w:styleId=\"{id}\"")).unwrap(); let at = at + sheet[at..].find("<w:pPr>").unwrap() + 7; let end = at + sheet[at..].find("</w:pPr>").unwrap(); if let Some(from) = sheet[at..end].find("<w:ind ") { let to = at + from + sheet[at + from..].find("/>").unwrap() + 2; sheet.replace_range(at + from..to, ""); } sheet.insert_str(at, says); }
    with(&bytes, &[
        ("word/numbering.xml", &format!("<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">{numbering}</w:numbering>")), ("word/styles.xml", &sheet),
        ("word/document.xml", &[&old[..old.find("<w:body>").unwrap() + 8], body, &old[old.rfind("<w:sectPr").unwrap()..]].concat()),
    ])
}
fn lvl(level: usize, says: &str) -> String { format!("<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/>{says}</w:lvl>") }
fn scheme(levels: &[&str]) -> String { format!("<w:abstractNum w:abstractNumId=\"3\">{}</w:abstractNum><w:num w:numId=\"5\"><w:abstractNumId w:val=\"3\"/></w:num>", levels.iter().enumerate().map(|(level, says)| lvl(level, says)).collect::<String>()) }
fn heading(level: usize, says: &str, text: &str) -> String { format!("<w:p><w:pPr><w:pStyle w:val=\"Heading{level}\"/>{says}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>") }
fn place(level: usize, list: u32) -> String { format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{list}\"/></w:numPr>") }
fn rule(text: &str, form: Form, gap: Gap) -> Option<Rule> { Some(Rule { gap, ..Rule::new(text, form).unwrap() }) }
fn body(bytes: &[u8]) -> String { let text = part(bytes, "word/document.xml"); text[text.find("<w:body>").unwrap()..].to_string() }

#[test]
fn what_a_file_says_of_them_is_read() {
    // By the styles: a tab is behind a number that nothing is said of, and the list says where the lines begin.
    let levels = ["<w:numFmt w:val=\"upperRoman\"/><w:pStyle w:val=\"Heading1\"/><w:lvlText w:val=\"Part %1.\"/><w:pPr><w:ind w:left=\"432\" w:hanging=\"432\"/></w:pPr>", "<w:numFmt w:val=\"decimal\"/><w:pStyle w:val=\"Heading2\"/><w:suff w:val=\"space\"/><w:lvlText w:val=\"%1.%2\"/>"];
    let sheet = [("Heading1", place(0, 5)), ("Heading2", place(1, 5))];
    let sheet: Vec<(&str, &str)> = sheet.iter().map(|(id, says)| (*id, says.as_str())).collect();
    let bytes = listing(&scheme(&levels), &sheet, &[heading(1, "", "One"), heading(2, "", "a"), heading(2, &place(0, 0), "without"), heading(2, "", "b"), heading(1, "", "Two"), heading(2, "", "c")].concat());
    let document = opened(&bytes).unwrap();
    assert_eq!(told(&document), ["Part I.>One", "I.1_a", "without", "I.2_b", "Part II.>Two", "II.1_c"]);
    assert_eq!(document.styles.numbers[..3], [rule("Part %1.", Form::Roman, Gap::Tab), rule("%1.%2", Form::Decimal, Gap::Space), None]);
    let look = document.styles.of(styles::HEADING);
    assert_eq!((look.left, look.first, document.paragraphs[0].own, document.paragraphs[2].own.number), (76, -76, styles::Says::default(), Some(false)));
    assert_eq!(document.source.places[..3], [Some((5, 0)), Some((5, 1)), None]);
    // By the headings themselves, with a level of the list that is not theirs, one that none of them has, and a start of its own.
    let levels = ["<w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1\"/>", "<w:numFmt w:val=\"lowerLetter\"/><w:lvlText w:val=\"%1-%2-%3\"/><w:pPr><w:ind w:left=\"567\"/></w:pPr>", "<w:numFmt w:val=\"bullet\"/><w:suff w:val=\"nothing\"/><w:lvlText w:val=\"\u{F0B7}\"/>"];
    let numbering = scheme(&levels).replace("</w:num>", "<w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"4\"/></w:lvlOverride></w:num>");
    let document = opened(&listing(&numbering, &[], &[heading(1, &place(1, 5), "One"), heading(1, &place(1, 5), "Two"), heading(2, &place(2, 5), "a"), heading(1, "", "Three")].concat())).unwrap();
    assert_eq!(told(&document), ["4-a->One", "4-b->Two", "•a", "Three"]);
    assert_eq!((document.paragraphs[0].own.left, document.paragraphs[3].own.left, document.paragraphs[3].own.number), (Some(100), None, Some(false)));
    // What no rule says is not shown: a list that begins anew at a heading, and what names such a level.
    let numbering = scheme(&["<w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1\"/>", "<w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.%2\"/>", "<w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"(%3)\"/>"]) + "<w:num w:numId=\"6\"><w:abstractNumId w:val=\"3\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>";
    let bytes = listing(&numbering, &[], &[heading(1, &place(0, 5), "One"), heading(1, &place(0, 5), "Two"), heading(2, &place(1, 5), "a"), heading(3, &place(2, 5), "i"), heading(1, &place(0, 6), "One again")].concat());
    let mut document = opened(&bytes).unwrap();
    assert_eq!(told(&document), ["One", "Two", "a", "(1)>i", "One again"]);
    // It stays in the file while its headings do, whatever else becomes of them.
    document.paragraphs[1].rich.push("!", Look::default());
    document.paragraphs[1].origin = None;
    let written = made(&document);
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?}", written.left);
    assert_eq!((body(&written.bytes), part(&written.bytes, "word/numbering.xml")), (body(&bytes).replace("Two<", "Two!<"), part(&bytes, "word/numbering.xml")));
}

/// The scheme of a file's headings.
fn theirs(bytes: &[u8]) -> String { part(bytes, "word/numbering.xml").split("</w:abstractNum>").find(|scheme| scheme.contains("<w:pStyle ")).unwrap_or("").to_string() }

#[test]
fn a_new_file_counts_them() {
    let mut document = blocks::read("# One\n\n## a\n\n### i\n\n## b\n\n## c\n\n1. an item\n\n# Two\n").unwrap();
    document.styles.numbers = [rule("Chapter %1.", Form::Decimal, Gap::Space), Some(Rule { start: 3, through: true, ..rule("%1.%2", Form::LowerLetter, Gap::Tab).unwrap() }), rule("<%2>", Form::Decimal, Gap::Nothing), None, None, None];
    document.paragraphs[3].own.number = Some(false);
    let written = made(&document);
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?}", written.left);
    assert!(theirs(&written.bytes).contains("<w:lvl w:ilvl=\"1\"><w:start w:val=\"3\"/><w:numFmt w:val=\"lowerLetter\"/><w:lvlRestart w:val=\"0\"/><w:pStyle w:val=\"Heading2\"/><w:suff w:val=\"tab\"/><w:lvlText w:val=\"%1.%2\"/><w:lvlJc w:val=\"left\"/></w:lvl>"), "{}", theirs(&written.bytes));
    let sheet = part(&written.bytes, "word/styles.xml");
    assert!((0..3).all(|level| sheet.contains(&place(level, 1))) && !sheet.contains(&place(3, 1)), "{sheet}");
    // Only the one without a number says anything of it.
    assert_eq!(body(&written.bytes).matches("<w:numId ").count(), 2);
    let again = opened(&written.bytes).unwrap();
    assert_eq!((told(&again), again.styles.numbers), (told(&document), document.styles.numbers));
    assert_eq!(told(&again), ["Chapter 1._One", "1.c>a", "<c>i", "b", "1.d>c", "Chapter 2._Two"]);
    // Its own headings are counted by the same lists: a new one, one without its number and one that has it again.
    let mut other = again.clone();
    other.paragraphs[4].own.number = Some(false);
    other.paragraphs[3].own.number = None;
    let mut new = other.paragraphs[1].clone();
    (new.origin, new.face) = (None, 0);
    other.paragraphs.push(new);
    for at in [3, 4] { other.paragraphs[at].origin = None; }
    let twice = made(&other);
    assert!(twice.lost.is_none() && twice.left.is_empty(), "{:?}", twice.left);
    assert_eq!(part(&twice.bytes, "word/numbering.xml"), part(&written.bytes, "word/numbering.xml"));
    assert_eq!(told(&opened(&twice.bytes).unwrap()), ["Chapter 1._One", "1.c>a", "<c>i", "1.d>b", "c", "Chapter 2._Two", "2.e>a"]);
    // Other rules: a list of their own, and nothing is left of the old one; then none at all.
    let mut other = again.clone();
    other.styles.numbers = WAYS[0].rules();
    let twice = made(&other);
    assert!(twice.lost.is_none() && twice.left.is_empty(), "{:?}", twice.left);
    assert_eq!(told(&opened(&twice.bytes).unwrap()), ["1_One", "1.1_a", "1.1.1_i", "b", "1.2_c", "2_Two"]);
    other.styles.numbers = Rules::default();
    let none = made(&other);
    assert!(none.lost.is_none() && none.left.is_empty(), "{:?}", none.left);
    assert_eq!(told(&opened(&none.bytes).unwrap()), ["One", "a", "i", "b", "c", "Two"]);
    assert!(!part(&none.bytes, "word/styles.xml").contains(&place(0, 1)));
}

/// The title of a list of contents is made like a heading, and has no number.
#[test]
fn the_title_of_contents_has_none() {
    let mut document = blocks::read("---\nwrite: 2\n---\n\n{.contents levels=2}\nContents\n\n# One\n\n## a\n\n# Two\n").unwrap();
    document.styles.numbers = WAYS[1].rules();
    let written = docx::write(&document, None, NONE, &|document| vec![Some(crate::ends::Folio::of(1)); document.paragraphs.len()]).unwrap();
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?}", written.left);
    let again = opened(&written.bytes).unwrap();
    // Without the marks that its lines lead to.
    let there: Vec<String> = told(&again).into_iter().map(|one| one.replace(OBJECT, "")).collect();
    assert_eq!((there, again.styles.numbers), (["1._One", "1.1._a", "2._Two"].map(String::from).to_vec(), document.styles.numbers));
    // Its lines have the numbers once, before their words.
    let text = body(&written.bytes);
    let lines = &text[..text.find("Heading1").unwrap()];
    assert_eq!(["1.", "1.1.", "2."].map(|number| lines.matches(&format!("<w:t>{number}</w:t>")).count()), [1, 1, 1], "{lines}");
    let sheet = part(&written.bytes, "word/styles.xml");
    let title = &sheet[sheet.find("w:styleId=\"TOCHeading\"").unwrap()..];
    assert!(title[..title.find("</w:style>").unwrap()].contains("<w:numId w:val=\"0\"/>"), "{sheet}");
}

/// What headings say themselves goes when they are counted otherwise.
#[test]
fn headings_that_say_it_themselves_are_counted_anew() {
    let levels = ["<w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1)\"/><w:pPr><w:ind w:left=\"567\" w:hanging=\"567\"/></w:pPr>"];
    let bytes = listing(&scheme(&levels), &[], &[heading(1, &place(0, 5), "One"), heading(1, "", "Without"), heading(1, &place(0, 5), "Two")].concat());
    let document = opened(&bytes).unwrap();
    assert_eq!(told(&document), ["1)>One", "Without", "2)>Two"]);
    // A new one says it as they do.
    let mut other = document.clone();
    other.paragraphs.push(Paragraph { origin: None, face: 0, ..document.paragraphs[0].clone() });
    let written = made(&other);
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?}", written.left);
    assert_eq!(body(&written.bytes).matches(&place(0, 5)).count(), 3);
    for (rules, expected, there) in [(WAYS[1].rules(), ["1._One", "Without", "2._Two"], 1), (Rules::default(), ["One", "Without", "Two"], 0)] {
        let mut other = document.clone();
        other.styles.numbers = rules;
        let written = made(&other);
        assert!(written.lost.is_none() && written.left.is_empty(), "{:?}", written.left);
        let again = opened(&written.bytes).unwrap();
        assert_eq!(told(&again), expected);
        // They stand where they stood.
        assert_eq!(again.paragraphs.iter().map(|p| usual::stands(&again.styles, p)).collect::<Vec<_>>(), document.paragraphs.iter().map(|p| usual::stands(&document.styles, p)).collect::<Vec<_>>());
        assert_eq!((body(&written.bytes).matches(&place(0, 5)).count(), body(&written.bytes).matches("<w:numId ").count()), (0, there));
    }
}

/// What is told where a file does not count its headings as it was to.
fn compared(document: &Document, rules: &Rules, written: &office::Written) {
    if !written.left.iter().any(|(what, _)| what.contains("numbered")) { return; }
    let there = opened(&written.bytes).unwrap();
    for rules in [*rules, headings::plain(rules), there.styles.numbers] { println!("{:?}", rules.map(|rule| rule.map(|rule| rule.words()))); }
    for (a, b) in told(document).iter().zip(told(&there)) { println!("{a:?} {b:?}"); }
}

#[test]
fn any_numbers_come_back() {
    let one = std::env::var("MIND_SEED").ok().and_then(|seed| seed.split_once('-').map(|(from, to)| from.parse().unwrap()..to.parse().unwrap()));
    for seed in one.unwrap_or(0..rounds(400)) {
        let document = any(seed * 6 + 5);
        let written = made(&document);
        compared(&document, &document.styles.numbers, &written);
        assert!(!written.left.iter().any(|(what, _)| what.contains("numbered")), "seed {seed}: {:?}", written.left);
        let again = opened(&written.bytes).unwrap();
        assert_eq!(again.styles.numbers, headings::plain(&document.styles.numbers), "seed {seed}");
        let same = made(&again);
        let (now, was) = (body(&same.bytes), body(&written.bytes));
        assert!(same.lost.is_none() && now == was, "seed {seed}: {:?} {:?}\n{}", same.lost, same.left, now.char_indices().zip(was.chars()).find(|((_, a), b)| a != b).map_or(String::new(), |((at, _), _)| format!("{}\n{}", now[at.saturating_sub(300)..].chars().take(700).collect::<String>(), was[at.saturating_sub(300)..].chars().take(700).collect::<String>())));
        // Counted otherwise, and not at all.
        for rules in [any((seed + 1) * 6 + 5).styles.numbers, Rules::default()] {
            let mut other = again.clone();
            other.styles.numbers = rules;
            let written = made(&other);
            if let Some(at) = written.lost { let there = docx::read(&written.bytes).unwrap(); panic!("seed {seed}: {at}\n{}\n{}", said(&other, at), said(&there, at)); }
            compared(&other, &rules, &written);
            assert!(!written.left.iter().any(|(what, _)| what.contains("numbered")), "seed {seed}: {:?}", written.left);
            let other = opened(&written.bytes).unwrap();
            assert_eq!(other.styles.numbers, headings::plain(&rules), "seed {seed}");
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
            if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{}{way}.docx", path.rsplit('/').next().unwrap().trim_end_matches(".docx")), &written.bytes).unwrap(); }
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
