//! The sections of `.docx` files with heads, feet and numbers of their own (000-APP-0419), for tests/write_screen_host.rs: what each
//! page has and how it is numbered, how they are reached and saved, and that pages after changes are those of a document set anew.
use super::papers::{docx_with, saves};
use super::*;
use crate::docx::ends::known;
use crate::ends::{self, End, Folio};
use crate::editing::Editor;
use crate::pages::flow::What;
use crate::pages::paging::{leads, Begins, Page, Pager};
use crate::pages::{Setting, POINT};
use crate::random::{self, Dice};
use mind::faces::Fonts;

/// A section on paper that has room for six lines: 250 by 200 points with 50 above and below.
fn section(names: &[&str], begins: &str, more: &str) -> String {
    let names: String = names.iter().map(|name| { let (on, id) = name.split_once(' ').unwrap(); format!("<w:{}Reference w:type=\"{on}\" r:id=\"{id}\"/>", if id.starts_with("header") { "header" } else { "footer" }) }).collect();
    format!("<w:sectPr>{names}<w:type w:val=\"{begins}\"/><w:pgSz w:w=\"5000\" w:h=\"4000\"/><w:pgMar w:top=\"1000\" w:right=\"500\" w:bottom=\"1000\" w:left=\"500\" w:header=\"200\" w:footer=\"200\" w:gutter=\"0\"/>{more}</w:sectPr>")
}
fn line(words: &str) -> String { format!("<w:p><w:r><w:t>{words}</w:t></w:r></w:p>") }
/// A paragraph that begins a page.
fn page(words: &str) -> String { format!("<w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>{words}</w:t></w:r></w:p>") }
fn last(words: &str, section: &str) -> String { format!("<w:p><w:pPr>{section}</w:pPr><w:r><w:t>{words}</w:t></w:r></w:p>") }
fn field(says: &str) -> String { format!("<w:fldSimple w:instr=\" {says} \"><w:r><w:t>7</w:t></w:r></w:fldSimple>") }
fn numbered(words: &str) -> String { format!("<w:p><w:r><w:t xml:space=\"preserve\">{words} </w:t></w:r>{}</w:p>", field("PAGE")) }
fn start(more: &str) -> String { format!("<w:pgNumType {more}/>") }
const TITLE: &str = "<w:titlePg/>";
fn read(bytes: Vec<u8>) -> Document {
    let (mut document, _) = files::read_named(&bytes, files::Named::of("ram:a.docx")).unwrap();
    document.source.package = bytes;
    document
}
/// The pages made in one go, with their heads and feet.
fn paged(document: &Document) -> Vec<Page> {
    let mut fonts = Fonts::new();
    let set = Setting::new(document, &|_| None).roomed(&mut fonts);
    let mut pager = Pager::new(&set);
    let all: Vec<Page> = std::iter::from_fn(|| pager.next(&set, &mut fonts)).collect();
    let begins: Vec<Vec<Begins>> = all.iter().map(|page| page.begins(&set)).collect();
    let folios: Vec<Option<Folio>> = all.iter().map(|page| page.known()).collect();
    let set = Setting { leads: leads(&set, begins.iter().zip(folios)), ..set };
    let count = all.len();
    all.into_iter().map(|page| page.dressed(&set, Some(count), &mut fonts)).collect()
}
fn lines<'p>(pieces: impl Iterator<Item = &'p crate::pages::flow::Piece>) -> String {
    pieces.filter_map(|piece| match &piece.what { What::Line { text, nth, .. } => { let line = text.lines[*nth]; Some(text.chars[line.from..line.to].iter().collect::<String>()) } _ => None }).collect::<Vec<_>>().join(" ")
}
/// The number of each page, its head, its words and its foot.
fn told(document: &Document) -> Vec<String> {
    paged(document).iter().map(|page| {
        let (above, below): (Vec<_>, Vec<_>) = page.ends.iter().partition(|(y, _)| *y < page.top);
        format!("{}: {} | {} | {}", page.known().unwrap(), lines(above.iter().map(|one| &one.1)), lines(page.pieces.iter().map(|put| &put.piece)), lines(below.iter().map(|one| &one.1)))
    }).collect()
}

#[test]
fn each_section_has_its_heads_and_its_numbers() {
    let body = [line("a"), page("b"), last("c", &section(&["default header1", "default footer1", "first header2"], "nextPage", &(start("w:fmt=\"lowerRoman\"") + TITLE))),
        line("d"), last("e", &section(&["default header3"], "nextPage", &start("w:start=\"1\""))),
        line("f"), page("g"), section(&["even header4"], "nextPage", "")].concat();
    let parts = [("header1", line("One")), ("footer1", numbered("page")), ("header2", line("Title")), ("header3", line("Two")), ("header4", line("Even"))];
    let parts: Vec<(&str, &str)> = parts.iter().map(|(name, text)| (*name, text.as_str())).collect();
    // The first page of a section has its own where the section says so, and no foot, as it names none.
    let plain = read(docx_with(&body, &parts, false));
    assert_eq!(told(&plain), ["i: Title | a | ", "ii: One | b c | page ii", "1: Two | d e | page 1", "2: Two | f | page 2", "3: Two | g | page 3"]);
    assert_eq!(files::in_words(&files::unshown(&plain)), [] as [&str; 0]);
    // With those of even numbers, which go by the number that is written.
    let even = read(docx_with(&body, &parts, true));
    assert_eq!(told(&even), ["i: Title | a | ", "ii:  | b c | ", "1: Two | d e | page 1", "2: Even | f | ", "3: Two | g | page 3"]);
}

#[test]
fn numbers_go_on_and_begin_anew() {
    let feet = numbered("");
    let of = |sections: &[(&str, &str)]| {
        let body: String = sections.iter().enumerate().map(|(nth, (begins, more))| { let own = section(if nth == 0 { &["default footer1"] } else { &[] }, begins, more); let word = format!("s{nth}"); if nth + 1 < sections.len() { last(&word, &own) } else { line(&word) + &own } }).collect();
        told(&read(docx_with(&body, &[("footer1", &feet)], false))).into_iter().map(|page| page.split(':').next().unwrap().to_string()).collect::<Vec<_>>().join(" ")
    };
    let at = |number: u32| start(&format!("w:start=\"{number}\""));
    assert_eq!(of(&[("nextPage", ""), ("nextPage", ""), ("nextPage", &at(7)), ("nextPage", "")]), "1 2 7 8");
    assert_eq!(of(&[("nextPage", &at(0)), ("nextPage", &start("w:fmt=\"upperLetter\"")), ("nextPage", &start("w:fmt=\"upperRoman\" w:start=\"4\""))]), "0 A IV");
    // One that begins an odd page comes after a page that has no number here, if it has to.
    assert_eq!(of(&[("nextPage", ""), ("oddPage", ""), ("oddPage", ""), ("evenPage", ""), ("evenPage", "")]), "1 3 5 6 8");
    assert_eq!(of(&[("oddPage", ""), ("nextPage", "")]), "1 2");
    assert_eq!(of(&[("evenPage", ""), ("nextPage", "")]), "1 2");
    // A page is the first one of a section that begins further down on it, and the next one is its second.
    assert_eq!(of(&[("nextPage", ""), ("continuous", &at(5)), ("nextPage", "")]), "1 6");
}

/// A section's end that comes after the break of a page is of that page, as Word has it.
#[test]
fn nothing_but_an_end_makes_no_page_of_a_section() {
    let broken = |own: &str| format!("<w:p><w:pPr>{own}</w:pPr><w:r><w:t>a</w:t></w:r><w:r><w:br w:type=\"page\"/></w:r></w:p>");
    let body = [broken(&section(&["default header1", "first header2"], "nextPage", TITLE)), line("b"), page("c"), section(&["default header3"], "continuous", "")].concat();
    let document = read(docx_with(&body, &[("header1", &line("One")), ("header2", &line("Title")), ("header3", &line("Two"))], false));
    assert_eq!(told(&document).into_iter().map(|page| page.replace([crate::doc::OBJECT, ' '], "")).collect::<Vec<_>>(), ["1:Title|a|", "2:Two|b|", "3:Two|c|"]);
}

/// A head that is higher than the margin moves the words of its own pages.
#[test]
fn a_high_head_has_its_room_on_its_pages_alone() {
    let high: String = (0..4).map(|nth| line(&format!("h{nth}"))).collect();
    let body = [last("a", &section(&["default header1"], "nextPage", "")), last("b", &section(&["default header2"], "nextPage", "")), line("c"), section(&["default header3"], "nextPage", "")].concat();
    let all = paged(&read(docx_with(&body, &[("header1", &line("One")), ("header2", &high), ("header3", &line("Two"))], false)));
    assert!(all[0].top == all[2].top && (all[0].top - 50 * POINT).abs() < POINT / 5, "{}", all[0].top);
    assert!(all[1].top > all[0].top + 5 * POINT, "{}", all[1].top);
    assert!(all[1].high < all[0].high);
}

/// The numbers of pages in lists of contents and in references are those that the pages have.
#[test]
fn contents_have_the_numbers_of_the_pages() {
    let head = |words: &str| format!("<w:p><w:pPr><w:pageBreakBefore/><w:outlineLvl w:val=\"0\"/></w:pPr><w:bookmarkStart w:id=\"1{words}\" w:name=\"_Toc{words}\"/><w:r><w:t>{words}</w:t></w:r><w:bookmarkEnd w:id=\"1{words}\"/></w:p>");
    let sign = |what: &str| format!("<w:r><w:fldChar w:fldCharType=\"{what}\"/></w:r>");
    let says = |words: &str| format!("<w:r><w:instrText xml:space=\"preserve\">{words}</w:instrText></w:r>");
    let entry = |words: &str, before: &str| format!("<w:p>{before}<w:hyperlink w:anchor=\"_Toc{words}\" w:history=\"1\"><w:r><w:t>{words}</w:t></w:r><w:r><w:tab/></w:r>{}{}{}<w:r><w:t>9</w:t></w:r>{}</w:hyperlink></w:p>", sign("begin"), says(&format!(" PAGEREF _Toc{words} \\h ")), sign("separate"), sign("end"));
    let list = [entry("Before", &[sign("begin"), says(" TOC \\o \"1-3\" \\h \\z \\u "), sign("separate")].concat()), entry("After", ""), format!("<w:p>{}</w:p>", sign("end"))].concat();
    let body = [list, head("Before"), last("x", &section(&["default footer1"], "nextPage", &start("w:fmt=\"lowerRoman\""))), head("After"), section(&[], "nextPage", &start("w:start=\"1\""))].concat();
    let document = read(docx_with(&body, &[("footer1", &numbered("p"))], false));
    let pages = told(&document);
    assert_eq!(pages[0], "i:  |  Before\u{2003}ii After\u{2003}1 | p i");
    assert_eq!(pdf::pages(&document, &|_, _| None).into_iter().map(|page| page.unwrap().to_string()).collect::<Vec<_>>(), ["ii", "1"]);
}

/// The menu leads from a page to the head it has; what is typed there is in that part of the file alone.
#[test]
fn a_page_leads_to_its_own_head() {
    let body = [last("a", &section(&["default header1", "default footer1"], "nextPage", "")), last("b", &section(&["default header2"], "nextPage", "")), line("c"), section(&["default header3"], "nextPage", "")].concat();
    let parts = [("header1", line("One")), ("footer1", numbered("page")), ("header2", line("Two")), ("header3", line("Three"))];
    let bytes = docx_with(&body, &parts.iter().map(|(name, text)| (*name, text.as_str())).collect::<Vec<_>>(), false);
    for shown in [true, false] {
        for (nth, name) in ["One", "Two", "Three"].into_iter().enumerate() {
            let mut s = Screen::new(Document::default());
            opens(&mut s, &bytes, "ram:a.docx");
            s.settings.pages = Some(shown);
            let at = s.editor.document.paragraphs.iter().enumerate().filter(|(_, p)| ends::of(p).is_none()).nth(nth).unwrap().0;
            s.editor.go(Place { paragraph: at, at: 0 }, false);
            draw(&mut s, 120, 40);
            let own = s.end(false);
            s.editor.head(own, false).unwrap();
            assert_eq!(s.editor.here().text(), name, "{shown}");
            typed(&mut s, "New ");
            let saved = saves(&mut s);
            assert_eq!((1..4).map(|nth| text_of(&saved, &format!("word/header{nth}.xml"))).collect::<Vec<_>>(), ["One", "Two", "Three"].map(|other| if other == name { format!("New {other}") } else { other.to_string() }), "{shown}");
            assert!(told(&read(saved))[nth].starts_with(&format!("{}: New {name} |", nth + 1)));
        }
    }
}
fn text_of(bytes: &[u8], name: &str) -> String {
    let xml = String::from_utf8(mind::package::Files::open(bytes, 1 << 26, "").unwrap().read(name).unwrap().unwrap()).unwrap();
    xml.split("<w:t").skip(1).map(|one| { let one = &one[one.find('>').unwrap() + 1..]; &one[..one.find('<').unwrap()] }).collect()
}

/// A file with any sections and heads.
fn any(dice: &mut Dice) -> Vec<u8> {
    let mut parts: Vec<(String, String)> = Vec::new();
    let mut body = String::new();
    let sections = 1 + dice.roll(5);
    for nth in 0..sections {
        let mut names = Vec::new();
        for on in ["default", "first", "even"] { for kind in ["header", "footer"] {
            if dice.roll(3) > 0 { continue; }
            let name = if !parts.is_empty() && dice.roll(4) == 0 { parts[dice.roll(parts.len())].0.clone() } else { let name = format!("{kind}{}", parts.len() + 1); let words = format!("{on}{nth}"); parts.push((name.clone(), match dice.roll(4) { 0 => numbered(&words), 1 => line(&words) + &line("more") + &line("more"), _ => line(&words) })); name };
            if name.starts_with(kind) { names.push(format!("{on} {name}")); }
        } }
        for _ in 0..1 + dice.roll(8) {
            let words: String = (0..dice.roll(30)).map(|_| *dice.one(&["word ", "a ", "longer ", "extraordinarily "])).collect();
            body += &match dice.roll(8) { 0 => page(&words), 1 => format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"900\"/><w:gridCol w:w=\"1900\"/></w:tblGrid>{}</w:tbl>", format!("<w:tr><w:tc>{}</w:tc><w:tc><w:p/></w:tc></w:tr>", line(&words)).repeat(1 + dice.roll(4))), 2 => numbered("at"), _ => line(&words) };
        }
        let mut more = match dice.roll(5) { 0 => start("w:start=\"1\""), 1 => start(&format!("w:fmt=\"lowerRoman\" w:start=\"{}\"", dice.roll(9))), 2 => start("w:fmt=\"upperLetter\""), _ => String::new() };
        if dice.roll(3) == 0 { more += TITLE; }
        let own = section(&names.iter().map(String::as_str).collect::<Vec<_>>(), *dice.one(&["continuous", "nextPage", "nextPage", "nextPage", "oddPage", "evenPage"]), &more);
        body += &if nth + 1 < sections { last(*dice.one(&["", "end"]), &own) } else { own };
    }
    docx_with(&body, &parts.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect::<Vec<_>>(), dice.roll(2) == 0)
}
/// All that is on a page.
fn whole(page: &Page) -> String {
    let mut out = format!("{:?} {:?} {} {}", page.known(), page.stands, page.top, page.high);
    let mut tell = |x: i32, y: i32, piece: &crate::pages::flow::Piece| { out += &format!("\n{x} {y} {}", piece.high); if let What::Line { text, nth, x } = &piece.what { let line = text.lines[*nth]; out += &format!(" {} {nth} {x} {} {} {:?}", text.paragraph, line.x, line.wide, text.chars[line.from..line.to].iter().collect::<String>()); } if let What::Rows(band) = &piece.what { out += &format!(" {:?}", band.rows); } };
    for put in page.pieces.iter().chain(&page.notes) { tell(put.x, put.y, &put.piece); }
    for (y, piece) in &page.ends { tell(0, *y, piece); }
    out
}

/// However such a document was changed and whichever pages were asked for before, they are those made in one go; and what is saved
/// has the same heads on the same pages.
#[test]
fn pages_of_sections_are_right_after_any_changes() {
    let (mut lost, mut compared) = (0, 0);
    for seed in std::env::var("MIND_SEED").map_or(1..=random::rounds(150), |seed| { let seed = seed.parse().unwrap(); seed..=seed }) {
        let mut dice = Dice((seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut editor = Editor::new(read(any(&mut dice)));
        let mut desk = desk::Desk::new(&editor, |_, _| None, String::new());
        let (mut clip, mut log) = (None, Vec::new());
        for _ in 0..8 {
            log.push(match dice.roll(8) {
                0 => { editor.undo(false); "undo" }
                1 => { editor.undo(true); "redo" }
                2 => { let ends = known(&editor.document); let all: Vec<End> = ends.of(0..usize::MAX).into_iter().collect(); if all.is_empty() { continue; } editor.head(Some(*dice.one(&all)), false).unwrap(); let _ = editor.typed('w'); "in a head" }
                _ => acts::acts(&mut dice, &mut editor, &mut clip),
            });
            if dice.roll(3) == 0 { continue; }
            desk.fit(&editor, (300, 100 + dice.roll(400)));
            for _ in 0..dice.roll(4) { desk.works(&editor); }
            if dice.roll(2) == 0 { continue; }
            if crate::contents::Contents::new(&editor.document).any() || !crate::refers::paged(&editor.document).is_empty() { continue; }
            let wanted: Vec<String> = paged(&editor.document).iter().map(whole).collect();
            while desk.works(&editor).is_some() {}
            for (nth, wanted) in wanted.iter().enumerate() {
                let got = desk.with(&editor.document, |desk, set| whole(&desk.leaf(nth, set).unwrap().page));
                let other = got.lines().map(Some).chain(std::iter::repeat(None)).zip(wanted.lines().map(Some).chain([None])).find(|(a, b)| a != b);
                assert!(got == *wanted, "seed {seed} page {nth} of {} after {log:?}: {other:?}{}", desk.main.count(), if std::env::var("MIND_SHOW").is_ok() { format!("\n{got}\nnot\n{wanted}") } else { String::new() });
            }
        }
        // Each section of the file has then what it has here.
        let written = files::written(&editor.document, Format::Docx, None, &|_, _| None, NOWHERE).unwrap();
        assert!(written.lost.is_none(), "seed {seed} after {log:?}");
        if !written.left.is_empty() { lost += 1; continue; }
        let has = |document: &Document| -> Vec<Vec<String>> {
            let ends = known(document);
            let words = |end: Option<End>| end.and_then(|end| ends.get(end)).map_or(String::new(), |range| document.paragraphs[range].iter().map(|p| p.text().replace([crate::doc::OBJECT, '?'], "")).filter(|words| !words.is_empty()).collect::<Vec<_>>().join("|"));
            (0..ends.sections.len().max(1)).map(|section| [(true, 1), (false, 2), (false, 3)].into_iter().flat_map(|(first, number)| [false, true].map(|foot| words(ends.on(&ends::Stands { section, first, number: Some(number) }, foot)))).collect()).collect()
        };
        let again = read(written.bytes);
        let (now, then) = (has(&editor.document), has(&again));
        if now.len() == then.len() { assert_eq!(then, now, "seed {seed} after {log:?}"); compared += 1; }
    }
    println!("{compared} files compared, {lost} could not say all");
    assert!(compared > 0);
}

/// Another kind of file has one head for all its pages: what the sections have beside is named before it is written, and is not in it.
#[test]
fn other_files_have_the_heads_of_one_section() {
    let bytes = docx_with(&(line("One") + &last("Two", &section(&["default header1"], "nextPage", "")) + &line("Three, with more words than the first") + &section(&["default header2"], "nextPage", "")), &[("header1", &line("Front")), ("header2", &line("Chapter"))], false);
    let document = read(bytes);
    for format in [Format::Odt, Format::Markdown] {
        let written = files::written(&document, format, None, &|_, _| None, NOWHERE).unwrap();
        assert!(written.lost.is_none() && files::in_words(&written.left).contains(&"heads and feet of pages, which other sections have".to_string()), "{:?}", written.left);
        let again = files::read(&written.bytes).unwrap().0;
        let heads: Vec<String> = again.paragraphs.iter().filter(|p| ends::of(p).is_some()).map(|p| p.text().to_string()).collect();
        assert!(heads.contains(&"Chapter".into()) && again.paragraphs.iter().all(|p| !ends::others(p)), "{heads:?}");
    }
    // A first page of its own is what the other kinds have too.
    let title = docx_with(&(line("One") + &last("Two", &section(&["first header1", "default header2"], "nextPage", TITLE)) + &line("Three, with more words than the first") + &section(&[], "nextPage", "")), &[("header1", &line("Front")), ("header2", &line("Chapter"))], false);
    assert!(files::written(&read(title), Format::Odt, None, &|_, _| None, NOWHERE).unwrap().left.is_empty());
    // A copy as another .docx file has all of them.
    let written = files::written(&document, Format::Docx, None, &|_, _| None, NOWHERE).unwrap();
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?}", written.left);
}
