//! A list of contents (258-APP-0366): how it is said in a file, what it has, how it is made and changed, and its lines in the text
//! view and on the pages, for tests/write_screen_host.rs.
use super::*;
use crate::contents::{self, Contents};
use crate::editing::Editor;
use crate::pages::{long, POINT};
use crate::ruled::pages;

const FRONT: &str = "---\nwrite: 2\n---\n\n";
/// The document's text without what says that it is one of ours.
fn text(s: &Screen) -> String { let text = super::text(s); text.strip_prefix(FRONT).map_or(text.clone(), Into::into) }
/// How wide the text of a usual page is, in tenths of a millimetre.
const WIDE: i32 = 1650;
/// Parts of so many pages each, with a part of a part in each.
fn parts(count: usize, lines: usize) -> String { (1..=count).map(|n| format!("# Part {n}\n\n{}## Inner {n}\n\nEnd of {n}.\n\n", (0..lines).map(|line| format!("Line {line} of part {n}.\n\n")).collect::<String>())).collect() }
fn listed(levels: u8) -> String { format!("{{.contents levels={levels}}}\nContents\n\n") }
fn all(s: &mut Screen) -> usize { said(s); while s.works().is_some() {} s.desk.as_ref().unwrap().main.count() }
/// The lines of a list on a page: the heading, the words as they are seen, and where the line begins and ends in tenths of a millimetre.
fn lines(s: &mut Screen, page: usize) -> Vec<(usize, String, i32, i32)> {
    s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| {
        let Some(leaf) = desk.leaf(page, set) else { return Vec::new() };
        let mut all = Vec::new();
        for put in &leaf.page.pieces {
            let crate::pages::flow::What::Line { text, nth, x } = &put.piece.what else { continue };
            let Some(head) = text.head else { continue };
            let line = text.lines[*nth];
            let last = text.glyphs(&line, &mut desk.fonts).1.pop().unwrap();
            all.push((head, text.chars[line.from..line.to].iter().map(|&c| if c == '\u{2003}' { '\t' } else { c }).collect::<String>(), x * 254 / (72 * POINT), (x + last.x + last.advance) * 254 / (72 * POINT)));
        }
        assert_eq!(all.len(), leaf.listed.len());
        all
    })
}
fn words(s: &mut Screen, page: usize) -> Vec<String> { lines(s, page).into_iter().map(|line| line.1).collect() }

#[test]
fn it_is_read_and_written() {
    let text = format!("{FRONT}{{.contents levels=2}}\nWhat is *in* it\n\n# One\n\n{{.contents levels=3 align=center page-break}}\nAll\n\n> {{.contents levels=6}}\n> Inner\n\n- {{.contents levels=1}}\n  Item\n");
    let (document, _) = files::read(text.as_bytes()).unwrap();
    let kinds: Vec<Option<u8>> = document.paragraphs.iter().map(contents::levels).collect();
    assert_eq!(kinds, [Some(2), None, Some(3), Some(6), Some(1)], "{}", writing::write(&document).text);
    // As it was, and the same when nothing of the file is at hand.
    assert_eq!(writing::write(&document).text, text);
    let mut other = document.clone();
    for paragraph in &mut other.paragraphs { paragraph.origin = None; }
    other.source = Source::default();
    let written = writing::write(&other);
    assert_eq!((written.lost, files::read(written.text.as_bytes()).unwrap().0.differs(&document)), (None, None), "{}", written.text);
    // Without a number it has the usual levels; with one that is none, or in a cell or a note, or in a text that is not ours, there is no list.
    let of = |text: &str| files::read(text.as_bytes()).unwrap().0.paragraphs.iter().filter_map(contents::levels).collect::<Vec<_>>();
    assert_eq!(of(&format!("{FRONT}{{.contents}}\nAll\n")), [contents::USUAL]);
    for text in [format!("{FRONT}{{.contents levels=7}}\nAll\n"), format!("{FRONT}{{levels=2}}\nAll\n"), format!("{FRONT}a[^n]\n\n[^n]:\n    {{.contents levels=2}}\n    All\n"), "{.contents levels=2}\nAll\n".into()] { assert_eq!(of(&text), [], "{text}"); }
}

#[test]
fn it_has_the_headings_of_the_text() {
    let text = format!("{FRONT}{}# *One* **and** more[^n]\n\n## `Two` lines  ![x](p.png)\n\n#\n\n> ### In a quote\n\n| # not | b |\n|---|---|\n| c | d |\n\n###### Six\n\n[^n]:\n    # Not this\n", listed(6));
    let (document, _) = files::read(text.as_bytes()).unwrap();
    let heads: Vec<(u8, String)> = contents::heads(&document).into_iter().map(|head| (head.level, head.words)).collect();
    assert_eq!(heads, [(1, "One and more".into()), (2, "Two lines".into()), (3, "In a quote".into()), (6, "Six".into())]);
    let list = Contents::new(&document);
    assert_eq!((list.places.as_slice(), list.next(0, 2), list.next(1, 1), list.next(2, 3), list.next(3, 5)), (&[0][..], Some(0), None, Some(2), None));
    // Without a list nothing is gathered.
    assert_eq!(Contents::new(&files::read(b"# One\n").unwrap().0), Contents::default());
    // The pages of headings that stay are known after a change: before it, after it, and all if there are as many.
    let made = |words: &[&str]| Contents { places: vec![0], named: Default::default(), heads: words.iter().enumerate().map(|(nth, words)| contents::Head { paragraph: nth + 1, level: 1, number: String::new(), words: words.to_string() }).collect() };
    let old = made(&["a", "b", "c", "d"]);
    for (new, pages) in [(vec!["a", "b", "c", "d"], vec![1, 2, 3, 4]), (vec!["a", "x", "c", "d"], vec![1, 2, 3, 4]), (vec!["a", "b", "x", "c", "d"], vec![1, 2, 0, 3, 4]), (vec!["a", "d"], vec![1, 4]), (vec![], vec![])] { assert_eq!(*made(&new).follow(&old, &[1, 2, 3, 4]), pages, "{new:?}"); }
}

#[test]
fn it_is_made_and_changed() {
    let mut s = open(&format!("{FRONT}# One\n\nabcd\n\n## Two\n\n### Three\n\n#### Four\n"));
    s.editor.put_cursor(1, 2);
    menu(&mut s, "Insert", "List of contents");
    has(&mut s, "headings 1 to 3");
    press(&mut s, KEY_ENTER);
    assert!(said(&mut s).contains("KIND=List of contents, headings 1 to 3"), "{}", said(&mut s));
    assert_eq!(text(&s), "# One\n\nab\n\n{.contents levels=3}\nContents\n\ncd\n\n## Two\n\n### Three\n\n#### Four\n");
    // The words typed are its title's; what follows its end is a paragraph after it.
    typed(&mut s, " here\nx");
    assert_eq!(text(&s), "# One\n\nab\n\n{.contents levels=3}\nContents here\n\nx\n\ncd\n\n## Two\n\n### Three\n\n#### Four\n");
    while !text(&s).contains("}\nContents\n\ncd") { s.key(letter('u', MOD_CTRL)); }
    // The same form changes the one the cursor is in.
    let rows = page(&mut s, 60, 30);
    let at = rows.iter().position(|row| row.trim() == "Contents").unwrap_or_else(|| panic!("{rows:#?}"));
    let below: Vec<String> = rows[at + 1..at + 6].iter().map(|row| row.trim_end().trim_start_matches(' ').to_string()).collect();
    assert_eq!(below, ["One", "Two", "Three", "", "cd"]);
    menu(&mut s, "Insert", "List of contents");
    has(&mut s, "This list of contents");
    s.key(key(KEY_RIGHT, 0));
    press(&mut s, KEY_ENTER);
    assert!(text(&s).contains("{.contents levels=4}\nContents\n"), "{}", text(&s));
    assert!(page(&mut s, 60, 30).iter().any(|row| row.trim() == "Four") );
    // One step each.
    s.key(letter('u', MOD_CTRL));
    assert!(text(&s).contains("levels=3"));
    s.key(letter('u', MOD_CTRL));
    assert_eq!(text(&s), "# One\n\nabcd\n\n## Two\n\n### Three\n\n#### Four\n");
    // Before a paragraph's first letter it stands before it, and an empty paragraph gives its place.
    s.editor.put_cursor(0, 0);
    assert_eq!(s.editor.contents(1), Ok(()));
    assert!(text(&s).starts_with("{.contents levels=1}\nContents\n\n# One\n\nabcd\n"), "{}", text(&s));
    let mut s = open(&format!("{FRONT}# Глава\n\na\n"));
    s.editor.put_cursor(1, 0);
    s.key(key(KEY_ENTER, 0));
    s.editor.put_cursor(1, 0);
    assert_eq!(s.editor.contents(2), Ok(()));
    assert_eq!(text(&s), "# Глава\n\n{.contents levels=2}\nСодержание\n\na\n");
    // As a paragraph again it is one without a list.
    assert_eq!(s.editor.kind(Kind::Body), Ok(()));
    assert_eq!(text(&s), "# Глава\n\nСодержание\n\na\n");
    // Its title parted by a line or by Enter: the second part is a paragraph.
    let mut s = open(&format!("{FRONT}{{.contents levels=2 align=center}}\nAll of it\n\n# One\n"));
    s.editor.put_cursor(0, 3);
    assert_eq!(s.editor.rule(), Ok(()));
    assert_eq!(text(&s), "{.contents levels=2 align=center}\nAll\n\n---\n\n&#32;of it\n\n# One\n");
    s.key(letter('u', MOD_CTRL));
    s.editor.put_cursor(0, 3);
    press(&mut s, KEY_ENTER);
    assert_eq!(text(&s), "{.contents levels=2 align=center}\nAll\n\n&#32;of it\n\n# One\n");
}

#[test]
fn it_stands_in_the_text_only() {
    let why = "A list of contents stands in the text itself: in no table, note, head or foot";
    let mut s = open(&format!("{FRONT}| a | b |\n|---|---|\n| c | d |\n\nx[^n]\n\n```\ncode\n```\n\n[^n]: note\n\n[^page-head]: head\n"));
    for (nth, p) in s.editor.document.paragraphs.clone().iter().enumerate() {
        s.editor.put_cursor(nth, 0);
        let wanted = if !contents::allowed(&p.within) { Err(why) } else if p.kind == Kind::Code { Err("There is no place for a list of contents inside of this") } else { Ok(()) };
        assert_eq!(s.editor.lists_contents(), wanted, "{p:?}");
        if wanted.is_err() { assert_eq!(s.editor.contents(2), wanted); }
    }
    s.editor.put_cursor(0, 0);
    menu(&mut s, "Insert", "List of contents");
    assert!(said(&mut s).contains(&format!("WRONG={why}")) && !said(&mut s).contains("DIALOG="), "{}", said(&mut s));
    // One that is pasted there is a paragraph.
    let mut from = open(&format!("{FRONT}a\n\n{{.contents levels=2}}\nAll\n\nb\n"));
    from.editor.put_cursor(0, 0);
    from.key(key(KEY_END, MOD_CTRL | MOD_SHIFT));
    let taken = from.editor.taken().unwrap();
    s.editor.put_cursor(0, 1);
    assert_eq!(s.editor.paste(&taken), Ok(()));
    assert!(s.editor.document.paragraphs.iter().all(|p| !matches!(p.kind, Kind::Contents(_))) && s.editor.document.paragraphs.iter().any(|p| p.text() == "All"));
    let last = s.editor.document.paragraphs.iter().position(|p| p.text().starts_with('x')).unwrap();
    s.editor.put_cursor(last, 1);
    assert_eq!(s.editor.paste(&taken), Ok(()));
    assert_eq!(s.editor.document.paragraphs.iter().filter_map(contents::levels).collect::<Vec<_>>(), [2]);
}

#[test]
fn its_lines_say_the_pages() {
    let mut s = pages(&format!("{FRONT}{}{}", listed(2), parts(3, 60)));
    let count = all(&mut s);
    assert!(count > 5, "{count}");
    // Which page each heading is on, by the pages themselves.
    let mut of = Vec::new();
    for page in 0..count { let set = s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(page, set).unwrap().spots.iter().filter(|spot| matches!(set.document.paragraphs[spot.paragraph].kind, Kind::Heading(_))).map(|spot| spot.paragraph).collect::<Vec<_>>()); of.extend(set.into_iter().map(|paragraph| (paragraph, page + 1))); }
    let wanted: Vec<String> = of.iter().map(|(paragraph, page)| format!("{}\t{page}", s.editor.document.paragraphs[*paragraph].text())).collect();
    assert_eq!(wanted.len(), 6);
    assert_eq!(words(&mut s, 0), wanted);
    // A level farther in, and all numbers end at the edge of the text.
    for (nth, line) in lines(&mut s, 0).into_iter().enumerate() {
        assert!((line.2 - (nth as i32 % 2) * contents::STEP).abs() <= 1 && (line.3 - WIDE).abs() <= 1, "{nth} {line:?}");
    }
    // A press on a line is one in its title; with Ctrl it leads to its heading.
    let (x, y) = s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| { let leaf = desk.leaf(0, set).unwrap(); let one = &leaf.listed[2]; ((one.from + one.to) / 2, one.y + one.high / 2) });
    let at = s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| { let seen = desk.seen(set); (seen[0].x + desk.scale.px(x), seen[0].y + desk.scale.px(y)) });
    let (left, top, ..) = s.area_dots();
    let ruler = s.ruler();
    s.dot = (left + at.0 as usize, top + ruler + at.1 as usize);
    assert_eq!(s.desk.as_mut().unwrap().listed_at(&s.editor, at.0, at.1), Some(of[2].0));
    assert_eq!(s.desk.as_mut().unwrap().place(&s.editor, at.0, at.1, None).map(|place| (place.paragraph, place.at)), Some((0, "Contents".len())));
}

/// A change before or after a heading, a new one, one that is gone and other words: the list has them, and what is seen stays.
#[test]
fn it_is_as_the_headings_are() {
    let mut s = pages(&format!("{FRONT}{}{}", listed(2), parts(4, 40)));
    let fresh = |s: &Screen| { let mut other = pages(&writing::write(&s.editor.document).text); all(&mut other); words(&mut other, 0) };
    all(&mut s);
    let last = |s: &Screen, words: &str| s.editor.document.paragraphs.iter().rposition(|p| p.text().starts_with(words)).unwrap();
    // Seen from the end of the document on, whatever is done there.
    let end = last(&s, "End of 4");
    s.editor.put_cursor(end, 0);
    said(&mut s);
    all(&mut s);
    let seen = caret(&mut s).unwrap();
    for (nth, act) in ["## Another\n", "x", "back"].into_iter().enumerate() {
        match nth {
            0 => { let _ = s.editor.enter(); s.editor.put_cursor(end, 0); let _ = s.editor.kind(Kind::Heading(2)); typed(&mut s, "Another"); }
            1 => { typed(&mut s, act); }
            _ => { let head = last(&s, "Part 4"); s.editor.put_cursor(head, 0); for _ in 0..4 { s.key(key(KEY_DELETE, 0)); } }
        }
        all(&mut s);
        assert_eq!(words(&mut s, 0), fresh(&s), "{act}");
        // A heading has more room above it, and larger letters.
        if nth < 2 { assert!(caret(&mut s).unwrap().1.abs_diff(seen.1) < 60, "{act}: {:?}, not {seen:?}", caret(&mut s)); }
    }
    // Far more headings: the list takes pages of its own, and all that follows is as many later.
    let mut s = pages(&format!("{FRONT}{}{}", listed(2), (0..120).map(|n| format!("# Head {n}\n\nText.\n\n")).collect::<String>()));
    let count = all(&mut s);
    assert!(words(&mut s, 1).first().is_some_and(|line| line.starts_with("Head ")));
    let told: Vec<String> = (0..count).flat_map(|page| words(&mut s, page)).collect();
    assert_eq!((told.len(), &told[119]), (120, &format!("Head 119\t{count}")));
    s.key(key(KEY_END, MOD_CTRL));
    all(&mut s);
    s.key(letter('u', MOD_CTRL));
    // Without headings, and without words of its own.
    let mut s = pages(&format!("{FRONT}{}a\n", listed(1)));
    assert_eq!((all(&mut s), words(&mut s, 0)), (1, vec![]));
    let mut s = pages(&format!("{FRONT}{}# One\n\na\n", listed(1)));
    s.editor.put_cursor(0, 8);
    for _ in 0..8 { s.key(key(KEY_BACKSPACE, 0)); }
    assert_eq!((all(&mut s), words(&mut s, 0)), (1, vec!["One\t1".to_string()]));
}

/// A heading of more than a line, and one that is wider than there is room for.
#[test]
fn long_headings_go_over_lines() {
    let words_ = "a long heading of many words that goes on and on ".repeat(5);
    let mut s = pages(&format!("{FRONT}{}# {}\n\n## {}\n\n# Short\n", listed(2), words_.trim(), "x".repeat(300)));
    all(&mut s);
    let lines = lines(&mut s, 0);
    let of = |head: usize| lines.iter().filter(|line| line.0 == head).collect::<Vec<_>>();
    for head in [0, 1] {
        let of = of(head);
        assert!(of.len() > 1 && of.iter().rev().skip(1).all(|line| !line.1.contains('\t') && line.3 <= WIDE - contents::APART + 1), "{of:?}");
        assert!(of.last().unwrap().1.ends_with("\t1") && (of.last().unwrap().3 - WIDE).abs() <= 1, "{of:?}");
    }
    assert_eq!(of(2).len(), 1);
    // In the text view too.
    s.canvas = false;
    let rows = page(&mut s, 50, 30);
    assert!(rows.iter().filter(|row| row.contains("heading of many") || row.contains("goes on")).count() > 2, "{rows:#?}");
}

/// In any document: each line is at its place, the pages said are those the headings are on, and nothing of the text is lost.
#[test]
fn any_list_is_right() {
    for seed in 0..random::rounds(60) {
        let mut document = random::any(seed);
        document.own = true;
        document.paragraphs.insert(0, Paragraph { kind: Kind::Contents(1 + (seed % 6) as u8), ..Paragraph::body("All") });
        let mut s = pages("a\n");
        (s.editor, s.desk) = (Editor::new(document), None);
        let count = all(&mut s);
        let list = Contents::new(&s.editor.document);
        let mut of = vec![0; list.heads.len()];
        for page in 0..count { for paragraph in s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(page, set).unwrap().spots.iter().filter(|spot| spot.line.as_ref().is_some_and(|(_, nth)| *nth == 0)).map(|spot| spot.paragraph).collect::<Vec<_>>()) { if let Some(head) = list.of(paragraph) { if of[head] == 0 { of[head] = page + 1; } } } }
        let (mut told, mut open) = (Vec::new(), Vec::new());
        for page in 0..count { for (head, words, from, to) in lines(&mut s, page) {
            // On the paper of that page, in tenths of a millimetre.
            let room = s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(page, set).unwrap().page.sheet.wide()) * 254 / 72 / pages::POINT;
            // Letters may be larger than all the room there is in a deep place.
            let large = room - from < 300 || s.editor.document.styles.of(0).size > 600;
            assert!(from >= 0 && (to <= room + 1 || large), "{seed}: {words} from {from} to {to} of {}\n{:?}\n{}", s.editor.document.paper.told(), self::lines(&mut s, page), random::all(&s.editor.document).join("\n"));
            // In a narrow place the tab and the number have lines of their own.
            if words.contains('\t') { open.push(head); }
            if let (Some(_), Ok(page)) = (open.last().filter(|&&open| open == head), words.rsplit('\t').next().unwrap_or("").parse::<usize>()) { told.push((head, page)); open.pop(); } } }
        let mut wanted = Vec::new();
        for &place in &list.places { let levels = contents::levels(&s.editor.document.paragraphs[place]).unwrap(); let mut from = 0; while let Some(nth) = list.next(from, levels) { wanted.push((nth, of[nth])); from = nth + 1; } }
        assert_eq!(told, wanted, "{seed}: {}", random::all(&s.editor.document).join("\n"));
    }
    let _ = long(0);
}

/// In a long document a heading is typed in at once: the pages from the list on are made again later, and what is seen stays.
#[test]
fn a_heading_of_a_long_document_is_typed_in() {
    let mut s = pages(&format!("{FRONT}{}{}", listed(2), parts(60, 45)));
    let count = all(&mut s);
    assert!(count > 80, "{count}");
    let head = s.editor.document.paragraphs.iter().position(|p| p.text() == "Part 50").unwrap();
    s.editor.put_cursor(head, 7);
    said(&mut s);
    let was = caret(&mut s).unwrap();
    for (nth, c) in "x and more".chars().enumerate() {
        s.key(letter(c, 0));
        let now = caret(&mut s).unwrap();
        let desk = s.desk.as_ref().unwrap();
        assert!(desk.main.count() < 40 && desk.near.is_some(), "{nth}: {} pages", desk.main.count());
        assert!(now.1.abs_diff(was.1) < 3, "{nth}: {now:?}, not {was:?}");
    }
    assert_eq!(all(&mut s), count);
    assert!(s.desk.as_ref().unwrap().near.is_none() && caret(&mut s).unwrap().1.abs_diff(was.1) < 3, "{:?}, not {was:?}", caret(&mut s));
    let told: Vec<String> = (0..4).flat_map(|page| words(&mut s, page)).collect();
    let on = s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| (0..count).find(|&nth| desk.leaf(nth, set).unwrap().spots.iter().any(|spot| spot.paragraph == head)).unwrap()) + 1;
    assert_eq!((told.len(), told[98].as_str()), (120, format!("Part 50x and more\t{on}").as_str()));
    // A change after all headings, or of words that are none of one, makes no more pages again than those after it.
    let last = s.editor.document.paragraphs.len() - 1;
    s.editor.put_cursor(last, 0);
    said(&mut s);
    s.key(letter('x', 0));
    caret(&mut s);
    assert!(s.desk.as_ref().unwrap().main.count() + 3 > count);
}

/// With Ctrl a press on a line of the list leads to its heading, in both views; without it, and with F11, the cursor is in the title.
#[test]
fn a_press_leads_to_a_heading() {
    for canvas in [false, true] {
        let text = format!("{FRONT}{}{}", listed(2), parts(3, 60));
        let mut s = if canvas { pages(&text) } else { open(&text) };
        all_seen(&mut s, canvas);
        let (x, y) = if canvas {
            let at = s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| { let seen = desk.seen(set); let one = &seen[0].leaf.listed[3]; (seen[0].x + desk.scale.px((one.from + one.to) / 2), seen[0].y + desk.scale.px(one.y + one.high / 2)) });
            let (left, top, ..) = s.area_dots();
            ((left + at.0 as usize) / 8, (top + s.ruler() + at.1 as usize) / 16)
        } else {
            let rows = draw(&mut s, 100, 40).0;
            let y = rows.iter().position(|row| row.contains("Inner 2")).unwrap();
            (rows[y].chars().count() - rows[y].chars().rev().skip_while(|c| !c.is_ascii_digit()).count() + 10, y)
        };
        let press = |s: &mut Screen, mods: u8| { s.key(Key(event(0, 0, mods))); s.modifiers = mods; if canvas { s.dot = (x * 8 + 4, y * 16 + 8); } s.pointer(x, y, POINTER_LEFT, 0); s.pointer(x, y, 0, 0); };
        press(&mut s, 0);
        assert_eq!(s.editor.cursor(), Place { paragraph: 0, at: 8 }, "{canvas}");
        press(&mut s, MOD_CTRL);
        let head = s.editor.document.paragraphs.iter().position(|p| p.text() == "Inner 2").unwrap();
        assert_eq!(s.editor.cursor(), Place { paragraph: head, at: 0 }, "{canvas}");
        s.modifiers = 0;
        s.editor.put_cursor(0, 2);
        self::press(&mut s, f(11));
        assert!(said(&mut s).contains("SAID=Ctrl with a press on a line of the list leads to its heading") && s.editor.cursor().paragraph == 0, "{}", said(&mut s));
    }
}
fn all_seen(s: &mut Screen, canvas: bool) { if canvas { all(s); } else { said(s); } }

/// A text that was plain is one of ours once a list is in it, and files of Word and LibreOffice have it as well.
#[test]
fn it_is_kept_as_far_as_a_file_can() {
    let mut s = open("# One\n\ntext\n");
    s.editor.put_cursor(0, 0);
    assert_eq!(s.editor.contents(3), Ok(()));
    assert_eq!(super::text(&s), format!("{FRONT}{{.contents levels=3}}\nContents\n\n# One\n\ntext\n"));
    for name in ["ram:b.docx", "ram:b.odt"] {
        named(&mut s, name);
        assert!(!said(&mut s).contains("DIALOG="), "{}", said(&mut s));
    }
    // One of them is changed as it is there already.
    let again = files::read(super::text(&s).as_bytes()).unwrap().0;
    assert_eq!(again.paragraphs.iter().filter_map(contents::levels).collect::<Vec<_>>(), [3]);
}

/// The lines in files of Word and LibreOffice have the pages that are shown and printed, with changes that are not settled too.
#[test]
fn its_lines_in_files_have_the_pages_that_are_shown() {
    let text = format!("{FRONT}{{.contents levels=2}}\nContents\n\n# One\n\n{}## Two\n\n{{page-break}}\n# Three\n\nend\n", "Some words of the text.\n\n".repeat(60));
    let document = files::read(text.as_bytes()).unwrap().0;
    let load = |_: &str, _: usize| None;
    let pages: Vec<u32> = pdf::pages(&document, &load).into_iter().map(|page| page.unwrap().number).collect();
    assert!(pages.len() == 3 && pages[0] == 1 && pages[1] >= 2 && pages[2] == pages[1] + 1, "{pages:?}");
    for format in [Format::Docx, Format::Odt] {
        let written = files::written(&document, format, None, &load, &|document| pdf::pages(document, &load)).unwrap();
        assert!(written.lost.is_none() && written.left.is_empty(), "{:?}", written.left);
        let files = package::Files::open(&written.bytes, 1 << 26, "broken").unwrap();
        let body = String::from_utf8(files.read(if format == Format::Docx { "word/document.xml" } else { "content.xml" }).unwrap().unwrap()).unwrap();
        for (words, page) in ["One", "Two", "Three"].iter().zip(&pages) {
            let line = &body[body.find(&format!(">{words}<")).unwrap()..];
            let line = &line[..line.find(if format == Format::Docx { "</w:p>" } else { "</text:p>" }).unwrap()];
            assert!(line.contains(&if format == Format::Docx { format!("<w:t>{page}</w:t>") } else { format!("<text:tab/>{page}<") }), "{words} {page}: {line}");
        }
        assert_eq!(files::read(&written.bytes).unwrap().0.paragraphs.iter().filter_map(contents::levels).collect::<Vec<_>>(), [2]);
    }
}
