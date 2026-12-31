//! Host tests of changes that are recorded while a text is edited (write/src/recording.rs, 258-APP-0348). Used by
//! tests/write_changes_host.rs, whose signs they read and write texts with; `I` am Bob here, and what Ann did was there before.
use crate::acts::types;
use crate::changes::*;
use crate::doc::*;
use crate::editing::{Editor, Place};
use crate::random::*;
use crate::tables::Cells;
use crate::{editor, seen, shown_as, writing};

fn bob() -> Hand { Hand { who: "Bob".into(), when: "2026-12-26T11:00:00".into(), moved: false } }
fn bobs(text: &str) -> Editor { let mut e = editor(text); e.hand = bob(); e.record(true).unwrap(); e }

/// What is done to a text where changes are recorded; nothing of it is missed, all of it can be undone, and taken back it is the
/// text as it was.
#[track_caller]
fn records(before: &str, what: impl FnOnce(&mut Editor), after: &str) {
    let mut one = bobs(before);
    let was = one.document.clone();
    what(&mut one);
    assert_eq!(seen(&one), after, "{before:?}");
    assert!(!one.missed(), "{before:?}");
    let text = writing::write(&one.document);
    assert!(text.lost.is_none(), "{}", text.text);
    while one.undo(false) {}
    assert!(one.document.paragraphs == was.paragraphs && !one.document.recording);
}
fn back(e: &mut Editor) { e.erase(true, false).unwrap(); }
fn del(e: &mut Editor) { e.erase(false, false).unwrap(); }

#[test]
fn what_is_typed_is_put_in() {
    records("a¦b", |e| types(e, "xy").unwrap(), "a<xy¦>b");
    records("a¦b", |e| types(e, "x\ny").unwrap(), "a<x/y¦>b");
    records("ab¦", |e| types(e, "\n").unwrap(), "ab</¦>");
    records("ab¦/c", |e| types(e, "\nx").unwrap(), "ab</x¦>/c");
    // Beside words that Ann took out it stands outside of them, and in hers it is of its own.
    records("a[bc]¦d", |e| types(e, "x").unwrap(), "a[bc]<x¦>d");
    let mut e = bobs("<a¦b>");
    types(&mut e, "x").unwrap();
    let hands: Vec<_> = e.document.paragraphs[0].rich.spans().map(|(_, look)| e.document.change(look.change).unwrap().came.as_ref().unwrap().who.clone()).collect();
    assert_eq!(hands, ["Ann", "Bob", "Ann"]);
    // What is typed on goes on the same change, even minutes after, but not on another day.
    let count = |e: &Editor| e.document.things.iter().filter(|thing| matches!(thing, Thing::Change(_))).count();
    let was = count(&e);
    e.hand.when = "2026-12-26T11:59:00".into();
    types(&mut e, "y").unwrap();
    assert_eq!(count(&e), was);
    e.hand.when = "2026-12-27T08:00:00".into();
    types(&mut e, "z").unwrap();
    assert_eq!(count(&e), was + 1);
}

#[test]
fn what_is_erased_stays_as_taken_out() {
    records("abc¦d", |e| { back(e); back(e); }, "a¦[bc]d");
    records("a¦bcd", |e| { del(e); del(e); }, "a[bc¦]d");
    records("ab cd¦", |e| e.erase(true, true).unwrap(), "ab ¦[cd]");
    records("a‹bc¦d", back, "a¦[bc]d");
    records("a‹bc¦d", del, "a[bc¦]d");
    records("a‹bc¦d", |e| types(e, "x").unwrap(), "a[bc]<x¦>d");
    // Words the user put in are gone; Ann's are put in and taken out.
    records("ab¦", |e| { types(e, "xy").unwrap(); back(e); }, "ab<x¦>");
    records("ab¦", |e| { types(e, "xy").unwrap(); for _ in 0..3 { back(e); } }, "a¦[b]");
    records("a<bc>¦d", back, "a<b¦[c]>d");
    // What is gone already is passed by.
    records("ab[cd]¦e", back, "a¦[bcd]e");
    records("a¦[bc]de", del, "a[bcd¦]e");
    records("‹a[b]c¦", back, "¦[abc]");
}

#[test]
fn ends_of_paragraphs_are_taken_out() {
    records("a/¦b", back, "a¦[/]b");
    records("a¦/b", del, "a[/¦]b");
    records("a‹b/c/d¦e", back, "a¦[b/c/d]e");
    records("a‹b/c¦d", |e| types(e, "x").unwrap(), "a[b/c]<x¦>d");
    // One the user made themselves is gone.
    records("a¦b", |e| { types(e, "\n").unwrap(); back(e); }, "a¦b");
    records("a¦b", |e| { types(e, "x\ny").unwrap(); back(e); back(e); back(e); }, "a¦b");
    records("ab¦/c", |e| { types(e, "\nx").unwrap(); let _ = e.select(Place { paragraph: 0, at: 1 }, Place { paragraph: 1, at: 1 }); back(e); }, "a¦[b]/c");
    // Once more where it is taken out already goes on to what is before.
    records("a/¦b", |e| { back(e); back(e); }, "¦[a/]b");
    records("a¦/b", |e| { del(e); del(e); }, "a[/b¦]");
    // A heading and what follows it.
    records("#a/¦b", back, "#a¦[/]b");
}

#[test]
fn a_switch_is_a_step_and_is_kept() {
    let mut e = editor("a¦");
    e.record(true).unwrap();
    assert!(e.document.recording);
    assert!(e.undo(false) && !e.document.recording);
    assert!(e.undo(true) && e.document.recording);
    e.record(false).unwrap();
    types(&mut e, "b").unwrap();
    assert_eq!(seen(&e), "ab¦");
}

#[test]
fn what_no_change_says_is_told() {
    let missed = |text: &str, what: &dyn Fn(&mut Editor)| { let mut e = bobs(text); let _ = e.missed(); what(&mut e); e.missed() };
    assert!(missed("‹ab¦", &|e| e.mark(STRONG).unwrap()));
    assert!(missed("ab¦", &|e| e.kind(Kind::Heading(1)).unwrap()));
    assert!(missed("ab¦", &|e| e.align(Align::Centre).unwrap()));
    assert!(missed("ab¦", &|e| e.code().unwrap()));
    // The looks of words that the user put in are a part of that.
    assert!(!missed("ab¦", &|e| { types(e, "xy").unwrap(); e.select(Place { paragraph: 0, at: 2 }, Place { paragraph: 0, at: 4 }); e.mark(STRONG).unwrap(); }));
    // Nor is anything missed that settles changes, speaks of the text or is undone.
    assert!(!missed("a<b¦>c", &|e| { e.settle_change(true).unwrap(); }));
    assert!(!missed("a‹b¦c", &|e| { e.comment(Remark::new("Bob", "", "why")).unwrap(); }));
    let mut e = bobs("‹ab¦");
    e.mark(STRONG).unwrap();
    assert!(e.missed() && !e.missed());
    e.undo(false);
    assert!(!e.missed());
}

/// Words put in from elsewhere, a line across the page, tables and their rows.
#[test]
fn whole_things_are_put_in_and_taken_out() {
    let clip = |text: &str| { let mut e = editor(text); e.select_all(); e.taken().unwrap() };
    records("a¦b", |e| e.paste(&clip("x")).unwrap(), "a<x¦>b");
    records("a¦b/c", |e| e.paste(&clip("x/y")).unwrap(), "a<x/y¦>b/c");
    records("ab¦/c", |e| e.paste(&clip("x/y")).unwrap(), "ab<x/y¦>/c");
    records("a‹b¦c", |e| e.paste(&clip("x")).unwrap(), "a[b]<x¦>c");
    let ends = |e: &Editor| e.document.paragraphs.iter().map(|p| { let change = e.document.change(p.end); (p.kind == Kind::Rule, p.text().to_string(), change.is_some_and(|c| c.came.is_some()), change.is_some_and(|c| c.gone.is_some())) }).collect::<Vec<_>>();
    let settled = |e: &Editor, accept: bool| { let mut e = Editor::new(e.document.clone()); let _ = e.settle_all(accept); shown_as(&e.document, None) };
    // A line across the page.
    let mut e = bobs("ab¦cd");
    e.rule().unwrap();
    assert_eq!(settled(&e, false), "abcd/");
    assert_eq!(e.document.paragraphs.iter().filter(|p| p.kind == Kind::Rule).count(), 1);
    // A table, and one of its rows.
    let mut e = bobs("ab¦");
    e.insert_table(2, 2, true).unwrap();
    types(&mut e, "x").unwrap();
    assert!(!e.missed(), "{:?}", ends(&e));
    assert_eq!(settled(&e, false), "ab/", "{:?}", ends(&e));
    assert!(e.settle_all(true).is_ok());
    let cells = e.document.paragraphs.len();
    e.change_table(Cells::Below).unwrap();
    assert!(!e.missed());
    assert_eq!(e.document.paragraphs.len(), cells + 2);
    assert!(e.settle_all(false).is_ok());
    assert_eq!(e.document.paragraphs.len(), cells);
    let at = e.document.paragraphs.iter().position(|p| p.text() == "x").unwrap();
    e.go(Place { paragraph: at, at: 0 }, false);
    e.change_table(Cells::RowsOut).unwrap();
    assert!(!e.missed());
    assert_eq!(e.document.paragraphs.len(), cells);
    let mut other = Editor::new(e.document.clone());
    assert!(other.settle_all(true).is_ok());
    assert_eq!(other.document.paragraphs.len(), cells - 2);
    e.change_table(Cells::Out).unwrap();
    assert_eq!(settled(&e, true), "ab//");
}

/// What is put in before a paragraph that begins a page begins it then; taken back, the page begins where it did.
#[test]
fn a_page_begins_where_it_did_once_what_came_is_taken_back() {
    let of = |text: &str| crate::blocks::read(text).unwrap();
    for clip in ["| a | b |\n|---|---|\n| c | d |\n", "one\n\ntwo\n", "---\n", "- one\n"] {
        let mut e = Editor::new(of("---\nwrite: 2\n---\none\n\n{page-break}\ntwo\n"));
        e.hand = bob();
        e.record(true).unwrap();
        e.go(Place { paragraph: 1, at: 0 }, false);
        e.paste(&of(clip)).unwrap();
        assert!(e.document.paragraphs[1].page.on() && e.document.paragraphs[2..].iter().all(|p| !p.page.on()) && !e.missed(), "{clip}");
        e.settle_all(false).unwrap();
        assert_eq!(e.document.paragraphs.iter().map(|p| (p.text(), p.page.on())).collect::<Vec<_>>(), [("one", false), ("two", true)], "{clip}");
    }
    // That a page begins with what is put in is no change that could be taken back.
    let mut e = bobs("ab¦");
    e.paste(&of("---\nwrite: 2\n---\n{page-break}\none\n")).unwrap();
    assert!(e.missed());
}

/// Words in the place of others.
#[test]
fn what_is_replaced_stays_before_what_takes_its_place() {
    records("¦ab ab", |e| { let _ = e.exchange(&[(0, 0..2, "x".into()), (0, 3..5, "yz".into())]); }, "[ab]<x> [ab]<yz¦>");
}

/// Edits of dice while changes are recorded: they are written and read again, taken back the text is what it was, and undone as well.
#[test]
fn edits_of_dice_are_recorded() {
    let (mut did, mut not, mut bad) = (std::collections::BTreeMap::new(), 0, Vec::new());
    let from = std::env::var("MIND_SEED").ok().and_then(|seed| seed.parse().ok()).unwrap_or(1);
    for seed in from..from + rounds(3000) {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut document = Document { own: true, ..Document::default() };
        grown(&mut dice, &mut document, &[], true, &[], 0);
        let mut e = Editor::new(document);
        e.hand = bob();
        e.record(true).unwrap();
        let was = e.document.clone();
        let (mut said, mut clip) = (Vec::new(), None);
        for _ in 0..1 + dice.roll(12) {
            let (before, cursor, anchor) = (e.document.clone(), e.cursor(), e.selection());
            let act = crate::acts::acts(&mut dice, &mut e, &mut clip);
            if e.missed() {
                // Not of those that are recorded.
                e = Editor::new(before);
                e.hand = bob();
                if let Some((from, to)) = anchor { e.select(if cursor == from { to } else { from }, cursor); } else { e.go(cursor, false); }
                not += 1;
                continue;
            }
            *did.entry(act).or_insert(0) += 1;
            said.push((act, all(&e.document)));
        }
        let written = writing::write(&e.document);
        let mut back = Editor::new(e.document.clone());
        let _ = back.settle_all(false);
        let other = settled(&back.document).differs(&settled(&was));
        if written.lost.is_some() || other.is_some() {
            let near = |of: &Document| { let of = settled(of); (0..2).map(|by| crate::random::said(&of, other.unwrap_or(0) + by)).collect::<Vec<_>>().join("\n      ") };
            let mut out = format!("SEED {seed} lost {:?} other {other:?}\nWANT  {}\nGOT   {}\nWAS\n  {}\n", written.lost, near(&was), near(&back.document), all(&was).join("\n  "));
            for (act, all) in &said { out += &format!("{act}\n  {}\n", all.join("\n  ")); }
            bad.push(out + &format!("BACK\n  {}\n", all(&back.document).join("\n  ")));
        }
    }
    println!("{did:?}, not recorded {not}, bad {}", bad.len());
    bad.sort_by_key(|text| text.len());
    for text in bad.iter().take(std::env::var("MIND_SHOW").ok().and_then(|n| n.parse().ok()).unwrap_or(3)) { println!("{text}"); }
    assert!(bad.is_empty());
}
/// Without what may be there or not: the comments, what a paragraph is that has nothing in it, and such ones at the end.
fn settled(document: &Document) -> Document { let mut e = Editor::new(document.clone()); e.uncomment(None); let mut other = e.document; for p in &mut other.paragraphs { if p.text().is_empty() && p.kind != Kind::Rule { *p = Paragraph::default(); } } while other.paragraphs.last().is_some_and(|p| *p == Paragraph { origin: None, ..Paragraph::default() }) { other.paragraphs.pop(); } other }

/// What is done to a text with changes, once all is accepted, is what the same does to the text with them accepted.
#[test]
fn accepted_it_is_what_would_have_been_done() {
    let (mut did, mut bad) = (std::collections::BTreeMap::new(), Vec::new());
    let from = std::env::var("MIND_SEED").ok().and_then(|seed| seed.parse().ok()).unwrap_or(1);
    let into = |e: &Editor, place: Place| { let mut e = Editor::new(e.document.clone()); e.go(place, false); let _ = e.settle_all(true); e.cursor() };
    for seed in from..from + rounds(3000) {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut document = Document { own: true, ..Document::default() };
        grown(&mut dice, &mut document, &[], true, &[], 0);
        let mut e = Editor::new(document);
        e.hand = bob();
        e.record(true).unwrap();
        for _ in 0..1 + dice.roll(8) {
            let mut place = || { let paragraph = dice.roll(e.document.paragraphs.len()); let at = dice.roll(e.document.paragraphs[paragraph].text().len() + 1); Place { paragraph, at } };
            let (one, other) = (place(), place());
            let select = dice.roll(4) == 0;
            e.go(one, false);
            let one = e.cursor();
            if select { e.go(other, true); }
            // Beside what is marked as gone, and beside a line across the page, the two may differ by an empty paragraph.
            let (from, to) = e.selection().unwrap_or((e.cursor(), e.cursor()));
            let calm = |p: &Paragraph| p.kind != Kind::Rule && !e.document.gone(p.end) && p.rich.spans().all(|(_, look)| !e.document.gone(look.change));
            if !e.document.paragraphs[from.paragraph.saturating_sub(1)..(to.paragraph + 2).min(e.document.paragraphs.len())].iter().all(calm) { continue; }
            let mut plain = Editor::new(Document { recording: false, ..accepted(e.document.clone()) });
            plain.go(into(&e, if select { e.selection().map_or(one, |(from, to)| if one == from { from } else { to }) } else { e.cursor() }), false);
            if select { let to = e.cursor(); plain.go(into(&e, to), true); }
            let (act, more) = (dice.roll(9), dice.roll(3) == 0);
            let before = all(&e.document);
            let at = (e.cursor(), e.selection());
            let make = |e: &mut Editor| match act {
                0 | 1 => { let _ = types(e, "ab c"); "type" }
                2 => { let _ = e.enter(); "enter" }
                3 | 4 => { let _ = e.erase(true, more); "backspace" }
                5 | 6 => { let _ = e.erase(false, more); "delete" }
                7 => { let _ = e.rule(); "rule" }
                _ => { let _ = e.change_table(if more { Cells::RowsOut } else { Cells::Below }); "rows" }
            };
            let act = make(&mut e);
            if e.missed() { break; }
            make(&mut plain);
            *did.entry(act).or_insert(0) += 1;
            let (now, then) = (settled(&accepted(e.document.clone())), settled(&plain.document));
            // Two paragraphs joined are the second one once accepted, and between two tables an empty one stays.
            let words = |of: &Document| of.paragraphs.iter().filter(|p| p.kind == Kind::Rule || !p.text().is_empty()).map(|p| (p.kind == Kind::Rule, p.text().to_string())).collect::<Vec<_>>();
            if words(&now) != words(&then) {
                let nth = (0..).find(|&nth| words(&now).get(nth) != words(&then).get(nth)).unwrap_or(0);
                let near = |of: &Document| (0..2).map(|by| crate::random::said(of, nth + by)).collect::<Vec<_>>().join("\n      ");
                // What takes the place of words of two paragraphs comes after both, marked as gone, and joins the second one.
                if from.paragraph < to.paragraph && matches!(act, "type" | "enter" | "rule") { break; }
                bad.push(format!("SEED {seed} {act} {more} at {at:?} paragraph {nth}\nWANT  {}\nGOT   {}\nBEFORE\n  {}\nAFTER\n  {}\n", near(&then), near(&now), before.join("\n  "), all(&e.document).join("\n  ")));
                break;
            }
        }
    }
    println!("{did:?}, bad {}", bad.len());
    bad.sort_by_key(|text| text.len());
    for text in bad.iter().take(std::env::var("MIND_SHOW").ok().and_then(|n| n.parse().ok()).unwrap_or(3)) { println!("{text}"); }
    assert!(bad.is_empty());
}
