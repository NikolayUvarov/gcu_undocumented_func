//! Heads and feet of pages (258-APP-0362): how they are said, where they stand on the pages and what room they take, the cursor
//! in them, for tests/write_screen_host.rs.
use super::*;
use crate::desk::spots::Part;
use crate::ends::{End, Ends, On, Stands};
use crate::pages::{long, POINT};
use crate::ruled::pages;

/// Lines enough for so many pages and a half.
fn lines(pages: usize) -> String { (0..pages * 30 + 15).map(|n| format!("Line {n} of the text.\n\n")).collect() }
fn ours(head: &str, rest: &str, count: usize) -> Screen { pages(&format!("---\nwrite: 2{head}\n---\n\n{}{rest}", lines(count))) }

/// What stands in the margins of a page: each line with its part, its place below the sheet's upper edge in tenths of a
/// millimetre, and its words.
fn shown(s: &mut Screen, page: usize) -> Vec<(Part, i32, String)> {
    s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| {
        let Some(leaf) = desk.leaf(page, set) else { return Vec::new() };
        leaf.spots.iter().filter(|spot| spot.part.end()).map(|spot| (spot.part, spot.y * 254 / (72 * POINT), of(spot))).collect()
    })
}
fn of(spot: &crate::desk::spots::Spot) -> String { spot.line.as_ref().map_or(String::new(), |(text, nth)| { let line = &text.lines[*nth]; text.chars[line.from..line.to].iter().collect::<String>().trim_end().into() }) }
fn words(s: &mut Screen, page: usize) -> String { shown(s, page).into_iter().map(|(part, _, words)| format!("{part:?} {words}")).collect::<Vec<_>>().join("; ") }
/// The same after what was done.
fn seen(s: &mut Screen, page: usize) -> String { said(s); count(s); words(s, page) }
fn count(s: &mut Screen) -> usize { while s.works().is_some() {} s.desk.as_ref().unwrap().main.count() }

#[test]
fn they_are_read_and_written() {
    let text = "---\nwrite: 2 ends=10,8\n---\n\nThe text, page [#]{.page-number}.\n\n[^page-head]: The *report*\n\n[^page-foot]:\n    {align=center}\n    [#]{.page-number} of **[#]{.page-count}**\n\n[^first-page-head]:\n\n[^even-page-foot]: Even\n\n    - more\n";
    let (document, _) = files::read(text.as_bytes()).unwrap();
    assert_eq!(document.paper.ends, [100, 80]);
    let ends = Ends::new(&document);
    let said: Vec<(&str, String)> = ends::ENDS.iter().filter_map(|&end| Some((end.name(), document.paragraphs[ends.get(end)?].iter().map(|p| crate::clip::words(&document, p)).collect::<Vec<_>>().join("/")))).collect();
    assert_eq!(said, [("page-head", "The report".into()), ("page-foot", "[page] of [pages]".into()), ("first-page-head", String::new()), ("even-page-foot", "Even/more".to_string())]);
    assert!(ends.numbers && ends.counts);
    // As it was, and the same when nothing of the file is at hand.
    assert_eq!(writing::write(&document).text, text);
    let mut other = document.clone();
    for paragraph in &mut other.paragraphs { paragraph.origin = None; }
    other.source = Source::default();
    let written = writing::write(&other);
    assert_eq!((written.lost, files::read(written.text.as_bytes()).unwrap().0.differs(&document)), (None, None), "{}", written.text);
    // A text that is not ours has notes of these names, and one of ours has each once.
    let plain = files::read(b"a[^page-head]\n\n[^page-head]: b\n").unwrap().0;
    assert!(plain.paragraphs.iter().all(|p| ends::of(p).is_none()) && plain.paragraphs.len() == 2);
    let twice = files::read(b"---\nwrite: 2\n---\n\na\n\n[^page-head]: b\n\n[^page-head]: c\n").unwrap().0;
    assert_eq!(twice.paragraphs.iter().filter_map(ends::of).count(), 1);
    // In one that is ours from now on they have other names, and are notes yet.
    let mut plain = files::read(b"a[^page-head]\n\n[^page-head]: b\n\n[^page-head-note]: c\n").unwrap().0;
    plain.paper.ends = [100, 100];
    let written = writing::write(&plain);
    assert!(written.lost.is_none() && written.text.contains("a[^page-head-note-2]\n\n[^page-head-note-2]: b\n\n[^page-head-note]: c\n"), "{:?} {}", written.lost, written.text);
    // A document of heads and feet alone has a paragraph for its text.
    let alone = files::read(b"---\nwrite: 2\n---\n\n[^page-head]: b\n").unwrap().0;
    assert_eq!((alone.paragraphs.len(), ends::last(&alone.paragraphs)), (2, 0));
    assert_eq!(writing::write(&alone).text, "---\nwrite: 2\n---\n\n[^page-head]: b\n");
}

/// The number of the page and how many there are, said in the text itself: each page has its own, wherever the words stand.
#[test]
fn numbers_among_the_text_are_those_of_its_page() {
    let one = "This is [#]{.page-number} of [#]{.page-count}, *so*.\n\n{align=right}\nOf [#]{.page-count}: [#]{.page-number}\n\n{align=center tabs=30mm}\n[#]{.page-number}&#9;x\n\n| [#]{.page-number} | b |\n|---|---|\n| c | [#]{.page-count} |\n\n- note[^n]\n\n";
    let mut s = pages(&format!("---\nwrite: 2\n---\n\n{one}{}{}[^n]: At [#]{{.page-number}}.\n", lines(11), one.replace("[^n]", "")));
    assert_eq!(count(&mut s), 12);
    let text = |s: &mut Screen, page: usize| s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(page, set).unwrap().spots.iter().map(|spot| (of(spot), spot.line.as_ref().map_or(0, |(text, nth)| { let line = text.lines[*nth]; let last = *text.glyphs(&line, &mut mind::faces::Fonts::new()).1.last().unwrap(); spot.x + line.x + last.x + last.advance }))).collect::<Vec<_>>());
    for (page, number) in [(0, "1"), (11, "12")] {
        let all = text(&mut s, page);
        let words: Vec<&str> = all.iter().map(|line| line.0.as_str()).filter(|line| !line.starts_with("Line")).collect();
        let mut wanted = vec![format!("This is {number} of 12, so."), format!("Of 12: {number}"), format!("{number}\u{2003}x"), number.into(), "b".into(), "c".into(), "12".into(), "note".to_string() + if page == 0 { "1" } else { "" }];
        if page == 0 { wanted.push("At 1.".into()); }
        assert_eq!(words, wanted);
        // What stands at the right ends at the edge.
        let edge = all.iter().find(|line| line.0.starts_with("Of 12")).unwrap().1;
        assert!((edge - long(2100 - 200)).abs() < 40, "{edge}, not {}", long(2100 - 200));
    }
}

#[test]
fn a_page_has_that_of_its_number() {
    let (document, _) = files::read(b"---\nwrite: 2\n---\n\na\n\n[^page-head]: all\n\n[^first-page-head]: first\n\n[^even-page-foot]: even\n").unwrap();
    let ends = Ends::new(&document);
    let end = |foot, on| Some(End { foot, on });
    assert_eq!([None, Some(1), Some(2), Some(3)].map(|number| Stands { section: 0, first: number == Some(1), number }).map(|page| (ends.on(&page, false), ends.on(&page, true))), [
        (end(false, On::All), None), (end(false, On::First), None), (end(false, On::All), end(true, On::Even)), (end(false, On::All), None)]);
    assert!(ends.has(On::First) && ends.has(On::Even));
}

#[test]
fn they_stand_in_the_margins() {
    let mut s = ours("", "[^page-head]: Head\n\n[^page-foot]: Foot [#]{.page-number} of [#]{.page-count}\n\n[^first-page-head]:\n\n[^even-page-head]: Even\n", 3);
    let all = count(&mut s);
    assert!(all >= 4, "{all}");
    let told: Vec<String> = (0..3).map(|page| words(&mut s, page)).collect();
    assert_eq!(told, [format!("Head ; Foot Foot 1 of {all}"), format!("Head Even; Foot Foot 2 of {all}"), format!("Head Head; Foot Foot 3 of {all}")]);
    // 12.5 mm from the edges of A4, unless the document says otherwise.
    let heads = shown(&mut s, 2);
    assert_eq!((heads[0].1, (2970 - 125 - heads[1].1) / 10), (124, 5), "{heads:?}");
    let mut s = ours(" ends=5,20", "[^page-head]: Head\n", 1);
    assert_eq!(shown(&mut s, 0)[0].1, 49);
    // The text stands where it stood: there is room for a line in the margins.
    let (with, without) = (count(&mut s), count(&mut ours("", "", 1)));
    assert_eq!(with, without);
}

#[test]
fn high_ones_take_from_the_texts_room() {
    let many = |name: &str, count: usize| format!("[^{name}]:\n{}", (0..count).map(|n| format!("    {name} {n}\n\n")).collect::<String>());
    let first = |s: &mut Screen, page: usize| s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| { let leaf = desk.leaf(page, set).unwrap(); (leaf.page.top, leaf.page.high, leaf.spots.iter().find(|spot| spot.part == Part::Text).unwrap().y) });
    let mut s = ours("", &many("page-head", 6), 12);
    let (top, high, line) = first(&mut s, 0);
    assert!(top > long(400) && top < long(600) && line >= top && high == long(2970) - top - long(200), "{top} {high} {line}");
    assert!(count(&mut s) > count(&mut ours("", "", 12)));
    // Each page by its own: the first one has less.
    let mut s = ours("", &format!("{}\n[^first-page-head]: One\n", many("page-head", 6)), 2);
    assert_eq!((first(&mut s, 0).0, first(&mut s, 1).0), (long(200), top));
    // What would leave the text no room is seen as far as there is some.
    let mut s = ours("", &format!("{}{}", many("page-head", 90), many("page-foot", 90)), 1);
    let (top, high, _) = first(&mut s, 0);
    assert!(high >= POINT * 72 && top < long(2970) / 2, "{top} {high}");
    let all = shown(&mut s, 0);
    assert!(all.iter().filter(|line| line.0 == Part::Head).count() > 10 && all.iter().filter(|line| line.0 == Part::Foot).count() > 10);
    assert!(all.iter().all(|line| line.1 >= 0 && line.1 < 2970));
}

#[test]
fn the_number_in_the_margin_gives_way() {
    let counted = |s: &mut Screen, page: usize| s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(page, set).unwrap().page.counted(set));
    assert!(counted(&mut ours("", "", 1), 0));
    assert!(counted(&mut ours("", "[^page-head]: Head\n", 1), 0));
    assert!(!counted(&mut ours("", "[^page-head]: Head [#]{.page-number}\n", 1), 0));
    let mut s = ours("", "[^first-page-foot]:\n", 1);
    assert_eq!((counted(&mut s, 0), counted(&mut s, 1)), (false, true));
}

/// The room of the text, the head and the foot do not overlap, whatever stands in them, and a document's pages are the same
/// however they were come to.
#[test]
fn any_have_their_room() {
    for seed in (0..random::rounds(150)).map(|n| n * 5 + 3) {
        let document = random::any(seed);
        if !document.paragraphs.iter().any(|p| ends::of(p).is_some()) { continue; }
        let none = |_: &str| None;
        let mut fonts = mind::faces::Fonts::new();
        let set = crate::pages::Setting::new(&document, &none).roomed(&mut fonts);
        let mut pager = crate::pages::paging::Pager::new(&set);
        let mut nth = 0;
        while let Some(page) = pager.next(&set, &mut fonts) {
            nth += 1;
            let page = page.dressed(&set, Some(7), &mut fonts);
            assert_eq!(page.known(), Some(ends::Folio::of(nth)));
            assert!(page.top >= page.sheet.top && page.top + page.high <= page.sheet.height - page.sheet.bottom, "seed {seed}");
            assert!(page.high >= set.part(page.part).high().min(POINT * 36), "seed {seed}");
            for (y, piece) in &page.ends { assert!(*y >= 0 && (y + piece.high <= page.top || *y >= page.top + page.high) && y + piece.high <= page.sheet.height, "seed {seed}, page {nth}: {y}+{} in {}..{}", piece.high, page.top, page.top + page.high); }
            if nth > 200 { break; }
        }
    }
}

/// Heads and feet made by the menu, typed in, and told apart by a form.
#[test]
fn they_are_made_by_hand() {
    let mut s = ours("", "", 2);
    assert_eq!(count(&mut s), 3);
    let kind = |s: &mut Screen| { let said = said(s); let from = said.find("KIND=").unwrap() + 5; said[from..].split(" UNDO=").next().unwrap().to_string() };
    // The number that every page showed stays, in a foot of the document's own.
    menu(&mut s, "Insert", "Foot of the pages");
    assert_eq!(kind(&mut s), "Text, middle, in the foot of the pages");
    typed(&mut s, "Page ");
    assert_eq!([0, 1, 2].map(|page| seen(&mut s, page)), ["Foot Page 1", "Foot Page 2", "Foot Page 3"]);
    press(&mut s, KEY_END);
    typed(&mut s, " of ");
    menu(&mut s, "Insert", "How many pages");
    assert_eq!(seen(&mut s, 1), "Foot Page 2 of 3");
    assert!(text(&s).ends_with("\n\n[^page-foot]: {align=center}\n    Page [#]{.page-number} of [#]{.page-count}\n"), "{}", text(&s));
    // From the text it goes there too, and the cursor with it.
    s.key(key(KEY_HOME, MOD_CTRL));
    assert_eq!(kind(&mut s), "Text");
    menu(&mut s, "Insert", "The page's number");
    assert_eq!((seen(&mut s, 0), kind(&mut s)), ("Foot Page 1 of 3 1".into(), "Text, middle, in the foot of the pages".into()));
    s.key(letter('u', MOD_CTRL));
    assert_eq!((seen(&mut s, 0), kind(&mut s)), ("Foot Page 1 of 3".into(), "Text".into()));
    // One that is there is gone to, and nothing is done.
    let steps = s.editor.steps();
    menu(&mut s, "Insert", "Foot of the pages");
    assert_eq!((kind(&mut s), s.editor.steps()), ("Text, middle, in the foot of the pages".into(), steps));
    // The first page has its own: nothing, to begin with.
    menu(&mut s, "Insert", "Heads and feet");
    s.key(letter(' ', 0));
    press(&mut s, KEY_ENTER);
    assert!(said(&mut s).contains("SAID=Heads and feet: the first page has its own, 12.5 and 12.5 mm from the edges"), "{}", said(&mut s));
    assert_eq!((kind(&mut s), seen(&mut s, 0), seen(&mut s, 1)), ("Text, in the head of the first page".into(), "Head ; Foot ".into(), "Foot Page 2 of 3".into()));
    typed(&mut s, "Title page");
    assert_eq!((seen(&mut s, 0), seen(&mut s, 2)), ("Head Title page; Foot ".into(), "Foot Page 3 of 3".into()));
    // Even pages begin with what all have. The head that a page is to have is that of its number.
    menu(&mut s, "Insert", "Heads and feet");
    press(&mut s, KEY_DOWN);
    s.key(letter(' ', 0));
    press(&mut s, KEY_ENTER);
    assert_eq!(kind(&mut s), "Text, middle, in the foot of even pages");
    typed(&mut s, "Even: ");
    assert_eq!([0, 1, 2].map(|page| seen(&mut s, page)), ["Head Title page; Foot ", "Foot Even: Page 2 of 3", "Foot Page 3 of 3"]);
    s.key(key(KEY_HOME, MOD_CTRL));
    menu(&mut s, "Insert", "Head of the pages");
    assert_eq!(kind(&mut s), "Text, in the head of the first page");
    s.key(key(KEY_END, MOD_CTRL));
    menu(&mut s, "Insert", "Head of the pages");
    assert_eq!(kind(&mut s), "Text, in the head of the pages");
    typed(&mut s, "All");
    assert_eq!([0, 1, 2].map(|page| seen(&mut s, page)), ["Head Title page; Foot ", "Head All; Foot Even: Page 2 of 3", "Head All; Foot Page 3 of 3"]);
    // Both gone again, and the distances another; one step.
    let was = text(&s);
    menu(&mut s, "Insert", "Heads and feet");
    s.key(letter(' ', 0));
    press(&mut s, KEY_DOWN);
    s.key(letter(' ', 0));
    for words in ["5", "7,5"] { press(&mut s, KEY_DOWN); for _ in 0..6 { press(&mut s, KEY_BACKSPACE); } typed(&mut s, words); }
    press(&mut s, KEY_ENTER);
    let now = said(&mut s);
    assert!(now.contains(" ENDS=5,7.5 ") && now.contains("SAID=Heads and feet: the same on all pages, 5 and 7.5 mm from the edges"), "{now}");
    assert_eq!([0, 1, 2].map(|page| seen(&mut s, page)), ["Head All; Foot Page 1 of 3", "Head All; Foot Page 2 of 3", "Head All; Foot Page 3 of 3"]);
    assert_eq!(kind(&mut s), "Text, in the head of the pages");
    s.key(letter('u', MOD_CTRL));
    assert_eq!(text(&s), was);
    // Those of the first page made and those of even ones taken off at once: the cursor is in the new one, wherever it was.
    let mut both = ours("", "[^even-page-head]: Even\n\n    pages\n", 2);
    for down in [false, true] {
        let to = if down { both.editor.document.paragraphs.len() - 1 } else { 0 };
        both.editor.put_cursor(to, 0);
        assert_eq!(kind(&mut both), if down { "Text, in the head of even pages" } else { "Text" });
        menu(&mut both, "Insert", "Heads and feet");
        both_ticks(&mut both);
        assert_eq!(kind(&mut both), "Text, in the head of the first page");
        typed(&mut both, "First");
        assert_eq!([0, 1].map(|page| seen(&mut both, page)), ["Head First; Foot ", ""]);
        for _ in 0..2 { both.key(letter('u', MOD_CTRL)); }
    }
    // What is no distance is said in the form.
    menu(&mut s, "Insert", "Heads and feet");
    for words in ["", "", "200"] { press(&mut s, KEY_DOWN); for _ in 0..6 { if !words.is_empty() { press(&mut s, KEY_BACKSPACE); } } typed(&mut s, words); }
    press(&mut s, KEY_ENTER);
    has(&mut s, "no farther than the middle of the page");
    press(&mut s, KEY_ESC);
    // Comments and notes have no place there, and the words of a document are those of its text.
    for (what, why) in [('k', "The heads and feet of pages take no comments"), ('n', "The heads and feet of pages have no notes")] {
        s.key(letter(what, MOD_ALT));
        assert!(said(&mut s).contains(&format!("WRONG={why}")), "{}", said(&mut s));
    }
    menu(&mut s, "Edit", "Count words");
    has(&mut s, &format!("The document: {} words", 75 * 5));
}

// Both ticks of the form changed, and the form answered.
fn both_ticks(s: &mut Screen) { s.key(letter(' ', 0)); press(s, KEY_DOWN); s.key(letter(' ', 0)); press(s, KEY_ENTER); }

/// In the text view they stand after the text, and are made there for all pages.
#[test]
fn they_are_made_in_the_text_view() {
    let mut s = open("---\nwrite: 2\n---\n\n# One\n\n- a\n\n[^first-page-head]:\n    - *x*\n    - y\n");
    menu(&mut s, "Insert", "How many pages");
    assert!(text(&s).ends_with("[^page-foot]: {align=center}\n    [#]{.page-number} / [#]{.page-count}\n"), "{}", text(&s));
    menu(&mut s, "Insert", "Head of the pages");
    typed(&mut s, "- one\ntwo");
    // Even pages get a copy, with lists of its own.
    menu(&mut s, "Insert", "Heads and feet");
    press(&mut s, KEY_DOWN);
    s.key(letter(' ', 0));
    press(&mut s, KEY_ENTER);
    assert!(text(&s).ends_with("[^page-head]: - one\n    - two\n\n[^even-page-head]: - one\n    - two\n\n[^even-page-foot]: {align=center}\n    [#]{.page-number} / [#]{.page-count}\n"), "{}", text(&s));
    let lists: std::collections::BTreeSet<Id> = s.editor.document.paragraphs.iter().flat_map(|p| &p.within).filter_map(|frame| match frame { Frame::Item(item) => Some(item.list), _ => None }).collect();
    assert_eq!(lists.len(), 4);
    assert!(rows::outline(&s.editor.document).len() == 1);
    // Taken off, the cursor that was in one goes to the text.
    menu(&mut s, "Insert", "Heads and feet");
    s.key(letter(' ', 0));
    press(&mut s, KEY_DOWN);
    s.key(letter(' ', 0));
    press(&mut s, KEY_ENTER);
    assert_eq!(s.editor.cursor(), s.editor.start());
    assert_eq!(s.editor.document.paragraphs.iter().filter_map(ends::of).collect::<std::collections::BTreeSet<_>>().len(), 2);
}

/// A `.docx` file says itself what stands in the margins (258-APP-0363): no number that it has not is seen on its pages, nor on
/// those of a document that is one from now on.
#[test]
fn a_docx_file_shows_what_it_has() {
    let mut s = ours("", "[^page-head]: Head\n", 1);
    let counted = |s: &mut Screen| { said(s); count(s); s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(1, set).unwrap().page.counted(set)) };
    assert!(counted(&mut s));
    let all = count(&mut s);
    named(&mut s, "ram:b.docx");
    let bytes = s.bytes().to_vec();
    s.saved(Ok(1));
    assert!(said(&mut s).contains("FILE=ram:b.docx") && s.editor.document.source.dressed, "{}", said(&mut s));
    assert!(!counted(&mut s));
    // The same when it is opened again, whose foot can be made.
    opens(&mut s, &bytes, "ram:b.docx");
    assert_eq!((counted(&mut s), words(&mut s, 1), count(&mut s)), (false, "Head Head".into(), all));
    menu(&mut s, "Insert", "The page's number");
    assert_eq!(seen(&mut s, 1), "Head Head; Foot 2");
    // As a text of its own it has the number again.
    s.key(letter('u', MOD_CTRL));
    named(&mut s, "ram:c.md");
    s.saved(Ok(1));
    assert!(counted(&mut s));
}

/// Tabs of Word that lead to the middle and to the right of the room by themselves: the parts of a foot stand there.
#[test]
fn a_tab_that_says_where_it_leads() {
    let tab = |side: &str| format!("<w:r><w:ptab w:relativeTo=\"margin\" w:alignment=\"{side}\" w:leader=\"none\"/></w:r>");
    let run = |words: &str| format!("<w:r><w:t>{words}</w:t></w:r>");
    let line = |tabs: [&str; 2]| format!("<w:p>{}{}{}{}{}</w:p>", run("Left"), tab(tabs[0]), run("Mid"), tab(tabs[1]), run("Right"));
    let body = line(["center", "right"]) + &line(["right", "left"]) + "<w:tbl><w:tr><w:tc>" + &line(["center", "right"]) + "</w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl>";
    let mut s = pages("a\n");
    opens(&mut s, &crate::papers::docx(&body), "ram:a.docx");
    said(&mut s);
    count(&mut s);
    let lines: Vec<(String, i32, i32, Vec<(usize, i32)>)> = s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(0, set).unwrap().spots.iter().filter_map(|spot| { let (text, nth) = spot.line.as_ref()?; Some((of(spot), text.lines[*nth].x, set.sheet.wide(), text.tabs.iter().map(|tab| (tab.at, tab.wide)).collect())) }).collect());
    assert_eq!((lines[0].0.as_str(), lines[1].0.as_str()), ("Left\u{2003}Mid\u{2003}Right", "Left\u{2003}Mid"), "{lines:?}");
    // In the first line the two tabs take all the room that its words leave.
    let (wide, tabs) = (lines[0].2, &lines[0].3);
    assert!(tabs.len() == 2 && (tabs[0].1 - tabs[1].1).abs() < wide / 40 && tabs[0].1 + tabs[1].1 > wide / 2 && tabs[0].1 + tabs[1].1 < wide, "{lines:?}");
    // A table's columns are not made endless by them.
    assert!(lines.iter().any(|line| line.0.starts_with("Left") && line.3.iter().map(|tab| tab.1).sum::<i32>() < wide / 2), "{lines:?}");
    // The file keeps them.
    typed(&mut s, "x");
    assert!(matches!(press(&mut s, f(4)), Outcome::Save { .. }));
    let again = files::read_named(&s.bytes().to_vec(), files::Named::of("a.docx")).unwrap().0;
    assert_eq!(again.things.iter().filter(|thing| matches!(thing, Thing::Kept(kept) if kept.file.starts_with("<w:ptab"))).count(), 6);
}
