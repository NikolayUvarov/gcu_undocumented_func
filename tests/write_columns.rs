//! Text that stands in columns (000-APP-0418), for tests/write_screen_host.rs: the sections of `.docx` files on the pages, where they end,
//! the cursor and the mouse in them, and that pages after changes are those of a document set anew.
use super::papers::docx;
use super::ruled::{down, pages as shown, up};
use super::*;
use crate::editing::Editor;
use crate::pages::flow::What;
use crate::pages::paging::{Page, Pager};
use crate::pages::{Setting, POINT};
use crate::random::{self, Dice};
use mind::faces::Fonts;

/// The end of a section on paper so small that a column has room for some fifteen lines: 250 by 200 points.
fn section(begins: &str, columns: &str) -> String {
    format!("<w:sectPr><w:type w:val=\"{begins}\"/><w:pgSz w:w=\"6000\" w:h=\"5000\"/><w:pgMar w:top=\"500\" w:right=\"500\" w:bottom=\"500\" w:left=\"500\" w:header=\"200\" w:footer=\"200\" w:gutter=\"0\"/>{columns}</w:sectPr>")
}
fn line(words: &str) -> String { format!("<w:p><w:r><w:t>{words}</w:t></w:r></w:p>") }
fn lines(of: &str, count: usize) -> String { (1..=count).map(|nth| line(&format!("{of}{nth}"))).collect() }
/// A paragraph with the end of a section.
fn last(words: &str, section: &str) -> String { format!("<w:p><w:pPr>{section}</w:pPr>{}</w:p>", if words.is_empty() { String::new() } else { format!("<w:r><w:t>{words}</w:t></w:r>") }) }
const TWO: &str = "<w:cols w:num=\"2\" w:space=\"400\"/>";
const BREAK: &str = "<w:r><w:br w:type=\"column\"/></w:r>";
/// So many twentieths of a point.
fn twips(n: i32) -> i32 { n * POINT / 20 }
/// Lengths of papers are in tenths of a millimetre.
fn near(a: i32, b: i32) -> bool { (a - b).abs() < POINT / 20 }
fn read(body: &str) -> Document {
    let bytes = docx(body);
    let (mut document, _) = files::read_named(&bytes, files::Named::of("ram:a.docx")).unwrap();
    document.source.package = bytes;
    document
}
fn paged(document: &Document) -> Vec<Page> {
    let mut fonts = Fonts::new();
    let set = Setting::new(document, &|_| None).roomed(&mut fonts);
    let mut pager = Pager::new(&set);
    std::iter::from_fn(|| pager.next(&set, &mut fonts)).collect()
}
/// The words of each line of a page with the strip it stands in, where it begins and how far down it is.
fn words(page: &Page) -> Vec<(usize, i32, i32, String)> {
    page.pieces.iter().filter_map(|put| match &put.piece.what { What::Line { text, nth, x } => { let line = text.lines[*nth]; Some((put.strip, put.x + x + line.x, put.y, text.chars[line.from..line.to].iter().filter(|&&c| c != crate::doc::HARD).collect())) } _ => None }).collect()
}
/// What stands in each strip of each page: its lines with a blank between them.
fn strips(document: &Document) -> Vec<Vec<String>> {
    paged(document).iter().map(|page| (0..page.strips.len()).map(|strip| words(page).into_iter().filter(|line| line.0 == strip).map(|line| line.3).filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" ")).collect()).collect()
}
fn made(body: &[String]) -> Vec<Vec<String>> { strips(&read(&body.concat())) }

#[test]
fn columns_are_as_high_as_one_another_where_text_goes_on_below() {
    let body = |count: usize| [last("above", &section("nextPage", "")), lines("a", count - 1), last(&format!("a{count}"), &section("continuous", TWO)), line("below"), section("continuous", "")];
    let document = read(&body(6).concat());
    assert_eq!(strips(&document), [["above", "a1 a2 a3", "a4 a5 a6", "below"]]);
    let page = &paged(&document)[0];
    let all = words(page);
    let at = |words: &str| all.iter().find(|line| line.3 == words).map(|line| (line.1, line.2)).unwrap();
    // The second column begins where the first one and the room between them end, and as high.
    assert!(near(at("a4").0, twips(2700)) && at("a4").1 == at("a1").1);
    assert_eq!((at("a1").0, at("below").0), (0, 0));
    assert!(at("a3").1 < at("below").1 && at("below").1 - at("a3").1 < 20 * POINT && at("above").1 < at("a1").1);
    for (strip, wide) in page.strips.iter().zip([5000, 2300, 2300, 5000]) { assert!(near(strip.wide, twips(wide)), "{strip:?} {wide}"); }
    // The first ones have what is left over, and no line stands between them that the file does not ask for.
    assert_eq!(made(&body(5)), [["above", "a1 a2 a3", "a4 a5", "below"]]);
    assert!(page.bars.is_empty());
    // More than a page has room for goes over leaf: what is there is full, and the rest is as high as it must be.
    let long = made(&body(60));
    assert_eq!(long.len(), 2);
    let count = |words: &str| words.split(' ').count();
    assert!(count(&long[0][1]) == count(&long[0][2]) && count(&long[1][0]).abs_diff(count(&long[1][1])) < 2, "{long:?}");
    assert_eq!(long[1][2], "below");
}

#[test]
fn columns_before_the_end_of_a_page_are_filled_one_after_another() {
    // The last section, and one that another page follows.
    assert_eq!(made(&[lines("a", 6), section("nextPage", TWO)]), [["a1 a2 a3 a4 a5 a6"]]);
    assert_eq!(made(&[lines("a", 5), last("a6", &section("nextPage", TWO)), line("b"), section("nextPage", "")]), [["a1 a2 a3 a4 a5 a6"], ["b"]]);
    let all = made(&[lines("a", 70), section("nextPage", TWO)]);
    assert_eq!(all.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2, 1], "{all:?}");
    assert_eq!(all.concat().join(" "), (1..=70).map(|nth| format!("a{nth}")).collect::<Vec<_>>().join(" "));
    // Of one column there is nothing to be seen.
    assert_eq!(made(&[lines("a", 3), section("nextPage", "<w:cols w:num=\"1\" w:space=\"400\"/>")]), [["a1 a2 a3"]]);
}

#[test]
fn a_break_goes_on_in_the_next_column() {
    let parted = |before: &str, kind: &str, after: &str| format!("<w:p><w:r><w:t>{before}</w:t></w:r><w:r><w:br w:type=\"{kind}\"/></w:r><w:r><w:t>{after}</w:t></w:r></w:p>");
    // Among words, and behind them.
    let document = read(&[parted("one", "column", "two"), line("three"), format!("<w:p><w:r><w:t>four</w:t></w:r>{BREAK}</w:p>"), line("five"), section("nextPage", TWO)].concat());
    assert_eq!(strips(&document), [vec!["one", "two three four"], vec!["five"]]);
    // Nothing of it is missing on the pages.
    assert!(files::unshown(&document).is_empty());
    assert_eq!(made(&[parted("one", "page", "two"), section("nextPage", TWO)]), [["one"], ["two"]]);
    // In a text of one column that is the next page.
    assert_eq!(made(&[line("a"), parted("one", "column", "two"), section("nextPage", "")]), [["a one"], ["two"]]);
    assert_eq!(made(&[line("a"), parted("one", "page", "two"), section("nextPage", "")]), [["a one"], ["two"]]);
    // Columns that somebody ended are not made even beyond it.
    let all = made(&[format!("<w:p><w:r><w:t>a</w:t></w:r>{BREAK}</w:p>"), lines("b", 2), last("b3", &section("continuous", TWO)), line("c"), section("continuous", "")]);
    assert_eq!(all, [["a", "b1 b2 b3", "c"]]);
}

#[test]
fn a_section_begins_in_the_next_column() {
    // With as many columns as before it that is beside it; Word does so with tests' files of its own (0842, 1273, 1275).
    let of = |count: usize| format!("<w:cols w:num=\"{count}\" w:space=\"400\"/>");
    assert_eq!(made(&[line("a"), last("b", &section("nextPage", &of(2))), line("c"), section("nextColumn", &of(2))]), [["a b", "c"]]);
    // Else it is on the next page.
    assert_eq!(made(&[line("a"), last("b", &section("nextPage", &of(3))), line("c"), section("nextColumn", &of(2))]), [["a b"], ["c"]]);
    assert_eq!(made(&[line("a"), last("b", &section("nextPage", "")), line("c"), section("nextColumn", "")]), [["a b"], ["c"]]);
}

#[test]
fn the_end_of_a_section_alone_has_no_room() {
    let one = made(&[line("a"), last("b", &section("nextPage", TWO)), line("c"), section("continuous", "")]);
    let other = read(&[line("a"), line("b"), last("", &section("nextPage", TWO)), line("c"), section("continuous", "")].concat());
    assert_eq!((one, strips(&other)), (vec![vec!["a".to_string(), "b".into(), "c".into()]], vec![vec!["a".to_string(), "b".into(), "c".into()]]));
    let (page, all) = { let pages = paged(&other); (pages.len(), words(&pages[0])) };
    let y = |words: &str| all.iter().find(|line| line.3 == words).unwrap().2;
    assert!(page == 1 && y("c") - y("b") < 20 * POINT, "{all:?}");
    // A section that has nothing else has its line.
    let all = words(&paged(&read(&[last("a", &section("nextPage", "")), last("", &section("continuous", "")), line("c"), section("continuous", "")].concat()))[0]);
    assert!(all[2].2 - all[0].2 > 20 * POINT, "{all:?}");
}

const UNEVEN: &str = "<w:cols w:num=\"2\" w:equalWidth=\"0\"><w:col w:w=\"1200\" w:space=\"400\"/><w:col w:w=\"3400\"/></w:cols>";

#[test]
fn a_paragraph_goes_on_as_wide_as_the_next_column() {
    let long: String = (0..400).map(|nth| format!("w{nth} ")).collect();
    for jc in ["left", "both", "center", "right"] {
        let document = read(&[format!("<w:p><w:pPr><w:jc w:val=\"{jc}\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{long}</w:t></w:r></w:p>"), line("next"), section("nextPage", UNEVEN)].concat());
        let (pages, mut fonts) = (paged(&document), Fonts::new());
        let mut all = String::new();
        for page in &pages { for put in &page.pieces {
            let What::Line { text, nth, x } = &put.piece.what else { continue };
            let strip = page.strips[put.strip];
            let line = text.lines[*nth];
            let end = text.glyphs(&line, &mut fonts).1.last().map_or(0, |set| set.x + set.advance);
            assert!(put.x == strip.x && *x == 0 && line.x + end <= strip.wide + POINT, "{jc}: {} of {}", line.x + end, strip.wide);
            // All but the last one of it is filled.
            if text.chars.len() > 10 && *nth + 1 < text.lines.len() { assert!(end > strip.wide - 40 * POINT, "{jc}: {end} of {}", strip.wide); }
            all.extend(text.chars[line.from..line.to].iter().filter(|c| **c != '\u{ad}')); all.push(' ');
        } }
        assert_eq!(all.split_whitespace().collect::<Vec<_>>(), long.split_whitespace().chain(["next"]).collect::<Vec<_>>(), "{jc}");
        assert!(pages.len() > 1 && pages[0].strips.len() == 2 && near(pages[0].strips[1].x, twips(1600)));
    }
}

#[test]
fn a_line_stands_between_columns() {
    let pages = paged(&read(&[lines("a", 4), last("a5", &section("nextPage", "<w:cols w:num=\"3\" w:sep=\"1\" w:space=\"400\"/>")), line("b"), section("continuous", "")].concat()));
    let wide = twips((5000 - 800) / 3);
    let bars: Vec<_> = pages[0].bars.iter().map(|bar| (bar.x + bar.wide / 2, bar.y, bar.high)).collect();
    let high = pages[0].strips[0].high;
    assert!(bars.len() == 2 && bars.iter().all(|bar| (bar.1, bar.2) == (0, high)), "{bars:?}");
    for (bar, at) in bars.iter().zip([wide + twips(200), 2 * wide + twips(600)]) { assert!(near(bar.0, at), "{} {at}", bar.0); }
}

#[test]
fn notes_stand_at_the_foot_of_their_column() {
    let document = read(&[lines("a", 20), section("nextPage", TWO)].concat());
    let mut e = Editor::new(document);
    let put = |e: &mut Editor, words: &str| { let paragraph = (0..e.document.paragraphs.len()).find(|&nth| e.document.paragraphs[nth].text() == words).unwrap(); e.go(Place { paragraph, at: words.len() }, false); e.note().unwrap(); for c in "said".chars() { e.typed(c).unwrap(); } };
    put(&mut e, "a2");
    put(&mut e, "a19");
    let pages = paged(&e.document);
    let page = &pages[0];
    assert_eq!((pages.len(), page.strips.len()), (1, 2));
    let notes: Vec<_> = page.notes.iter().filter(|put| matches!(put.piece.what, What::Line { .. })).map(|put| (put.strip, put.x)).collect();
    let second = page.strips[1].x;
    assert_eq!(notes, [(0, 0), (1, second)]);
    assert!(near(second, twips(2700)) && page.bars.len() == 2);
    for (bar, x) in page.bars.iter().zip([0, second]) { assert!(bar.x == x && near(bar.wide, twips(2300) / 3)); }
    // They end where the page does, below the words.
    for strip in [0, 1] { let end = page.notes.iter().filter(|put| put.strip == strip).map(|put| put.y + put.piece.high).max().unwrap(); assert!(end == page.high && page.strips[strip].y + page.strips[strip].high < end); }
}

/// The pages of a file as the program shows them.
fn screen(body: &str) -> Screen { let mut s = shown("a\n"); opens(&mut s, &docx(body), "ram:a.docx"); sheets(&mut s, 120, 40); s }
fn here(s: &Screen) -> String { s.editor.here().text().replace(crate::doc::OBJECT, "") }

#[test]
fn the_cursor_goes_from_one_column_to_the_next() {
    let mut s = screen(&[last("above", &section("nextPage", "")), lines("a", 5), last("a6", &section("continuous", TWO)), line("below"), lines("b", 40), section("continuous", TWO)].concat());
    press(&mut s, KEY_END);
    let order = |s: &mut Screen, key: u16, count: usize| (0..count).map(|_| { press(s, key); sheets(s, 120, 40); here(s) }).collect::<Vec<_>>();
    let all: Vec<String> = ["a1", "a2", "a3", "a4", "a5", "a6", "below"].map(String::from).into_iter().chain((1..=40).map(|nth| format!("b{nth}"))).collect();
    assert_eq!(order(&mut s, KEY_DOWN, 47), all);
    // Up from below the columns it is in the nearest one.
    let back: Vec<String> = all.iter().rev().skip(1).filter(|words| !["a4", "a5", "a6"].contains(&words.as_str())).cloned().chain(["above".into()]).collect();
    assert_eq!(order(&mut s, KEY_UP, 44), back);
    order(&mut s, KEY_DOWN, 4);
    assert_eq!(order(&mut s, KEY_UP, 2), ["a3", "a2"]);
}

/// A dot of the screen that a line of the first page is at, so many points from where its words begin.
fn dot(s: &mut Screen, words: &str, aside: i32) -> (usize, usize) {
    let (left, top, ..) = s.area_dots();
    let (x, y) = s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| {
        let seen = desk.seen(set);
        let spot = seen[0].leaf.spots.iter().find(|spot| set.document.paragraphs[spot.paragraph].text().trim_end_matches(crate::doc::OBJECT) == words).unwrap();
        (seen[0].x + desk.scale.px(spot.x + aside * POINT), seen[0].y + desk.scale.px(spot.y + spot.high / 2))
    });
    (left + x as usize, top + y as usize + s.ruler())
}

#[test]
fn a_press_in_a_column_is_for_its_lines() {
    let mut s = screen(&[last("above", &section("nextPage", "")), lines("a", 4), last("a5", &section("continuous", TWO)), line("below"), section("continuous", "")].concat());
    // Beside the words, and where the next column has no line at that height.
    for (words, aside, wanted) in [("a1", 2, "a1"), ("a1", 100, "a1"), ("a4", 2, "a4"), ("a5", 60, "a5"), ("a2", 120, "a2"), ("a3", 160, "a5"), ("below", 200, "below"), ("above", 200, "above")] {
        let at = dot(&mut s, words, aside);
        down(&mut s, at); up(&mut s, at);
        assert_eq!(here(&s), wanted, "{words} {aside}");
        sheets(&mut s, 120, 40);
    }
    // What is dragged over goes from the one to the other.
    let (from, to) = (dot(&mut s, "a2", -1), dot(&mut s, "a4", 60));
    down(&mut s, from); down(&mut s, to); up(&mut s, to);
    assert_eq!(chosen(&s), "a2\na3\na4");
}

/// Sections of all sorts with words, tables, lists and breaks in them.
fn any(dice: &mut Dice) -> String {
    let mut body = String::new();
    let sections = 1 + dice.roll(5);
    for nth in 0..sections {
        let mut piece = String::new();
        for _ in 0..1 + dice.roll(8) {
            let words: String = (0..dice.roll(40)).map(|_| *dice.one(&["word ", "a ", "longer ", "extraordinarily "])).collect();
            let text = format!("<w:r><w:t xml:space=\"preserve\">{words}</w:t></w:r>");
            piece += &match dice.roll(12) {
                0 => format!("<w:p>{text}{BREAK}{text}</w:p>"),
                1 => format!("<w:p>{text}{BREAK}</w:p>"),
                2 => format!("<w:p>{BREAK}{text}</w:p>"),
                3 => format!("<w:p>{text}<w:r><w:br w:type=\"page\"/></w:r>{text}</w:p>"),
                4 => format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"900\"/><w:gridCol w:w=\"1900\"/></w:tblGrid>{}</w:tbl>", format!("<w:tr><w:tc><w:p>{text}</w:p></w:tc><w:tc><w:p/></w:tc></w:tr>").repeat(1 + dice.roll(4))),
                5 => format!("<w:p><w:pPr><w:pBdr><w:top w:val=\"single\" w:sz=\"8\"/><w:bottom w:val=\"single\" w:sz=\"8\"/></w:pBdr><w:shd w:val=\"clear\" w:fill=\"DDDDDD\"/></w:pPr>{text}</w:p>"),
                6 => format!("<w:p><w:pPr><w:keepNext/><w:jc w:val=\"both\"/></w:pPr>{text}</w:p>"),
                _ => format!("<w:p>{text}</w:p>"),
            };
        }
        let columns = *dice.one(&["", TWO, TWO, UNEVEN, "<w:cols w:num=\"3\" w:sep=\"1\" w:space=\"200\"/>", "<w:cols w:num=\"9\" w:space=\"700\"/>"]);
        let own = section(*dice.one(&["continuous", "continuous", "continuous", "nextPage", "nextColumn"]), columns);
        if nth + 1 < sections { let words = *dice.one(&["", "end"]); piece += &last(words, &own); } else { piece += &own; }
        body += &piece;
    }
    body
}
/// All that is on the pages, and what is wrong with it.
fn told<'p>(pages: impl IntoIterator<Item = &'p Page>) -> Vec<String> {
    pages.into_iter().map(|page| {
        let mut out = format!("{} {:?} {:?}", page.number, page.strips, page.bars);
        for put in page.pieces.iter().chain(&page.notes) {
            out += &format!("\n{} {} {} {} {}", put.strip, put.x, put.y, put.again, put.piece.high);
            if let What::Line { text, nth, x } = &put.piece.what { let line = text.lines[*nth]; out += &format!(" {} {nth} {x} {} {} {:?}", text.paragraph, line.x, line.wide, text.chars[line.from..line.to].iter().collect::<String>()); }
            if let What::Rows(band) = &put.piece.what { out += &format!(" {:?} {:?}", band.rows, band.columns.edges); }
            assert!(put.y + put.piece.high <= page.high + POINT || page.strips.len() == 1 || put.piece.high > page.high / 2, "below the page's end: {out}");
        }
        out
    }).collect()
}

#[test]
fn pages_with_columns_are_right_after_any_changes() {
    for seed in std::env::var("MIND_SEED").map_or(1..=random::rounds(150), |seed| { let seed = seed.parse().unwrap(); seed..=seed }) {
        let mut dice = Dice((seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let document = read(&any(&mut dice));
        // No word is lost, and none stands twice.
        let body: String = document.paragraphs.iter().map(|paragraph| paragraph.text()).collect::<String>().replace(crate::doc::OBJECT, "");
        let pages = paged(&document);
        let mut seen = String::new();
        fn add(out: &mut String, piece: &crate::pages::flow::Piece) {
            match &piece.what { What::Line { text, nth, .. } => { let line = text.lines[*nth]; out.extend(&text.chars[line.from..line.to]); } What::Rows(band) => for cell in &band.cells { for piece in &cell.pieces { add(out, piece); } }, _ => {} }
        }
        for put in pages.iter().flat_map(|page| &page.pieces).filter(|put| !put.again) { add(&mut seen, &put.piece); }
        let bare = |text: &str| { let mut all: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect(); all.sort_unstable(); all };
        assert_eq!(bare(&seen), bare(&body), "seed {seed}");
        let mut editor = Editor::new(document);
        let mut desk = desk::Desk::new(&editor, |_, _| None, String::new());
        let (mut clip, mut log) = (None, Vec::new());
        for _ in 0..8 {
            log.push(match dice.roll(8) { 0 => { editor.undo(false); "undo" } 1 => { editor.undo(true); "redo" } _ => acts::acts(&mut dice, &mut editor, &mut clip) });
            if dice.roll(3) == 0 { continue; }
            desk.fit(&editor, (300, 100 + dice.roll(400)));
            for _ in 0..dice.roll(4) { desk.works(&editor); }
            if dice.roll(2) == 0 { continue; }
            // The pages that are named in the text are known to neither before all are made.
            if crate::contents::Contents::new(&editor.document).any() || !crate::refers::paged(&editor.document).is_empty() { continue; }
            let wanted = told(&paged(&editor.document));
            let count = wanted.len();
            let got: Vec<String> = (0..count).map(|nth| desk.with(&editor.document, |desk, set| told([&desk.leaf(nth, set).unwrap().page]).remove(0))).collect();
            for (nth, (got, wanted)) in got.iter().zip(&wanted).enumerate() {
                let other = got.lines().map(Some).chain(std::iter::repeat(None)).zip(wanted.lines().map(Some).chain([None])).find(|(a, b)| a != b);
                assert!(got == wanted, "seed {seed} page {nth} of {count} after {log:?}: {other:?}{}", if std::env::var("MIND_SHOW").is_ok() { format!("\n{got}\nnot\n{wanted}") } else { String::new() });
            }
        }
    }
}

#[test]
fn what_the_pages_lack_of_sections_is_still_said() {
    let said = |body: String| files::in_words(&files::unshown(&read(&body))).join(", ");
    let of = |more: &str| [line("a"), last("b", &section("continuous", more)), line("c"), section("continuous", "")].concat();
    assert_eq!((said(of(TWO)), said(of(UNEVEN))), (String::new(), String::new()));
    assert_eq!(said(of("<w:lnNumType w:countBy=\"5\"/>")), "sections, whose paragraphs stay");
    // A break in a cell ends no column.
    let cell = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"900\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r>{BREAK}<w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>");
    assert_eq!(said([cell, section("nextPage", TWO)].concat()), "breaks of pages and columns within a paragraph");
}
