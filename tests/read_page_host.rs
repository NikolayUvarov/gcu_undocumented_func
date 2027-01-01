//! Host tests of `read`'s page view (266-APP-0325): lines set in fonts, their edges and what they are broken at, pages of
//! pixels, links and pictures on them, and a page painted dot by dot.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/read_page_host.rs -o <out> && <out>
extern crate alloc;
extern crate self as mind;

#[allow(dead_code)]
#[path = "../libmind/src/json.rs"]
mod json;
#[allow(dead_code)]
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[allow(dead_code)]
#[path = "../libmind/src/xml.rs"]
mod xml;
#[allow(dead_code)]
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[allow(dead_code)]
#[path = "../libmind/src/deflate.rs"]
mod deflate;
#[allow(dead_code)]
#[path = "../libmind/src/zip.rs"]
mod zip;
#[allow(dead_code)]
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[allow(dead_code)]
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[allow(dead_code)]
#[path = "../libmind/src/png.rs"]
mod png;
#[allow(dead_code)]
#[path = "../libmind/src/bmp.rs"]
mod bmp;
#[allow(dead_code)]
#[path = "../libmind/src/gif.rs"]
mod gif;
#[path = "../libmind/src/webp.rs"]
mod webp;
#[path = "../libmind/src/vp8.rs"]
mod vp8;
#[path = "../libmind/src/vp8_tables.rs"]
mod vp8_tables;
#[path = "../libmind/src/vp8l.rs"]
mod vp8l;
#[allow(dead_code)]
#[path = "../libmind/src/picture.rs"]
mod picture;
#[allow(dead_code)]
#[path = "../libmind/src/html.rs"]
mod html;
#[allow(dead_code)]
#[path = "../common/font16.rs"]
mod font16;
#[allow(dead_code)]
#[path = "../libmind/src/opentype.rs"]
mod opentype;
#[allow(dead_code)]
#[path = "../libmind/src/outline.rs"]
mod outline;
#[allow(dead_code)]
#[path = "../libmind/src/metafile/mod.rs"]
mod metafile;
#[allow(dead_code)]
#[path = "../libmind/src/voice"]
mod voice { pub mod math; }
#[allow(dead_code)]
#[path = "../libmind/src/cff.rs"]
mod cff;
#[allow(dead_code)]
#[path = "../libmind/src/raster.rs"]
mod raster;
#[allow(dead_code)]
#[path = "../libmind/src/shape.rs"]
mod shape;
#[allow(dead_code)]
#[path = "../read/src/archive.rs"]
mod archive;
#[allow(dead_code)]
#[path = "../read/src/book.rs"]
mod book;
#[allow(dead_code)]
#[path = "../libmind/src/charset.rs"]
mod charset;
#[allow(dead_code)]
#[path = "../libmind/src/css.rs"]
mod css;
#[allow(dead_code)]
#[path = "../read/src/documents.rs"]
mod documents;
#[allow(dead_code)]
#[path = "../read/src/compound.rs"]
mod compound;
#[allow(dead_code)]
#[path = "../read/src/doc.rs"]
mod doc;
#[allow(dead_code)]
#[path = "../read/src/docx.rs"]
mod docx;
#[allow(dead_code)]
#[path = "../read/src/embedded.rs"]
mod embedded;
#[allow(dead_code)]
#[path = "../read/src/epub.rs"]
mod epub;
#[allow(dead_code)]
#[path = "../read/src/fb2.rs"]
mod fb2;
#[allow(dead_code)]
#[path = "../read/src/find.rs"]
mod find;
#[allow(dead_code)]
#[path = "../libmind/src/letters.rs"]
mod letters;
#[allow(dead_code)]
#[path = "../libmind/src/faces.rs"]
mod faces;
#[allow(dead_code)]
#[path = "../libmind/src/breaking.rs"]
mod breaking;
#[allow(dead_code)]
#[path = "../read/src/flow.rs"]
mod flow;
#[allow(dead_code)]
#[path = "../read/src/formats.rs"]
mod formats;
#[allow(dead_code)]
#[path = "../libmind/src/hyphen.rs"]
mod hyphen;
#[allow(dead_code)]
#[path = "../read/src/keep.rs"]
mod keep;
#[allow(dead_code)]
#[path = "../read/src/layout.rs"]
mod layout;
#[allow(dead_code)]
#[path = "../read/src/looks.rs"]
mod looks;
#[allow(dead_code)]
#[path = "../read/src/making.rs"]
mod making;
#[allow(dead_code)]
#[path = "../libmind/src/numbers.rs"]
mod numbers;
#[allow(dead_code)]
#[path = "../read/src/page.rs"]
mod page;
#[allow(dead_code)]
#[path = "../read/src/pages.rs"]
mod pages;
#[allow(dead_code)]
#[path = "../read/src/pictures.rs"]
mod pictures;
#[allow(dead_code)]
#[path = "../read/src/text.rs"]
mod text;
#[allow(dead_code)]
#[path = "../read/src/typeset.rs"]
mod typeset;
#[allow(dead_code)]
#[path = "../read/src/xhtml.rs"]
mod xhtml;

use book::{Align, Block, Book, Look, Place};
use faces::{Dots, Face, Fonts, Way, PIXEL};
use hyphen::Hyphens;
use layout::{Kind, Laid, Line};
use looks::Looks;
use page::{paint, plan, Colours, Reading, PAPERS, SIZES};
use pages::{Pager, Setting};

const STORY: [&str; 3] = [
    "Старый смотритель поднимался на маяк каждый вечер, когда солнце касалось воды. Лестница была узкой, ступеней насчитывалось двести сорок, и на каждой площадке он останавливался перевести дух. Внизу шумел прибой, вверху, под стеклянным куполом, ждала его лампа — старая, медная, начищенная до блеска.",
    "— Опять туман, — сказал он вслух. — Значит, ночь будет долгой.",
    "The keeper wrote down the wind, the waves and the number of sails on the horizon; nobody had ever asked him for these figures, but he went on writing them, evening after evening, in a careful hand."];

// xorshift
struct Random(u64);
impl Random { fn below(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 % n.max(1) as u64) as usize } }

fn block(text: &str) -> Block { Block { text: text.into(), indent: true, ..Block::default() } }

fn image(name: &str) -> String {
    let bytes = std::fs::read(format!("tests/data/images/{name}")).unwrap();
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    bytes.chunks(3).map(|three| {
        let n = (three[0] as usize) << 16 | (*three.get(1).unwrap_or(&0) as usize) << 8 | *three.get(2).unwrap_or(&0) as usize;
        (0..4).map(|i| if i <= three.len() { LETTERS[n >> (18 - 6 * i) & 63] as char } else { '=' }).collect::<String>()
    }).collect()
}

/// A book with some of each, also tests/data/read/page.fb2, which QEMU's check reads.
fn pilot() -> Vec<u8> {
    let sections: String = (1..5).map(|i| format!(
        "<section><title><p>Глава {i}</p><p>О том, как смотритель поднялся на маяк и что он оттуда увидел</p></title><epigraph><p>Туман не спрашивает, кого он прячет.</p><text-author>Из журнала маяка</text-author></epigraph>{}<image l:href='#map' title='Карта берега'/><subtitle>* * *</subtitle><p>Он сказал <strong>громко</strong> и <emphasis>тихо</emphasis>, что <a l:href='#n1' type='note'>[1]</a> <code>let x = 1;</code> всё это <strikethrough>неправда</strikethrough>, H₂O и x² + y⁵ → ∞.</p><poem><stanza><v>Когда над морем медленно светало,</v><v>И гасли звёзды в сером серебре,</v></stanza></poem><cite><p>{}</p></cite></section>",
        STORY.iter().cycle().take(8).map(|p| format!("<p>{p}</p>")).collect::<String>(), STORY[0])).collect();
    format!("<?xml version='1.0' encoding='utf-8'?><FictionBook xmlns='http://www.gribuser.ru/xml/fictionbook/2.0' xmlns:l='http://www.w3.org/1999/xlink'><description><title-info><author><first-name>Иван</first-name><last-name>Морской</last-name></author><book-title>Огонь и туман</book-title></title-info></description><body>{sections}</body><body name='notes'><section id='n1'><title><p>1</p></title><p>{} {}</p></section></body><binary id='map' content-type='image/png'>{}</binary></FictionBook>",
        "Ступеней было двести сорок, и каждую он знал.", STORY[2], image("big.png")).into_bytes()
}

fn open(bytes: Vec<u8>) -> Box<dyn Book> { formats::book(bytes, None, false, 32 << 20).unwrap_or_else(|why| panic!("{why}")) }

fn picture(name: &str, dots: &[u32], width: usize) {
    let Ok(at) = std::env::var("MIND_PICTURES") else { return };
    let mut out = format!("P6\n{} {}\n255\n", width, dots.len() / width).into_bytes();
    for dot in dots { out.extend([(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8]); }
    std::fs::write(format!("{at}/{name}.ppm"), out).unwrap();
}

// The page a pager is at as the program shows it: painted, then its pictures.
fn painted(book: &dyn Book, pager: &mut Pager, (width, height): (usize, usize), size: u16, colours: &Colours, marks: &[Place], hit: Option<find::Hit>) -> (Vec<u32>, page::Painted) {
    let plan = plan(width, height, size, book.lines() == book::Lines::AsIs);
    if pager.setting() != plan.setting { pager.set(book, plan.setting); }
    let (mut dots, name) = (vec![0; width * height], book.name());
    let reading = Reading { book, title: &name, marks: &mut marks.iter().copied(), hit };
    let painted = paint(&mut Dots { dots: &mut dots, width, height }, reading, pager, &plan, colours, "");
    let mut pictures = pictures::Pictures::new(colours.paper);
    for one in &painted.drawn { if let Ok(picture) = pictures.read(book, one.link, (one.area.w, one.area.h), width * height) { page::picture(&mut Dots { dots: &mut dots, width, height }, picture, one); } }
    (dots, painted)
}

fn lines_of(laid: &Laid, block: usize) -> Vec<Line> { laid.lines.iter().filter(|line| line.block == block && line.kind == Kind::Text).copied().collect() }
fn words_of(laid: &Laid, line: &Line) -> String { let words: String = laid.shown(line).map(|(_, ch)| ch).collect(); if line.hyphen { words + "-" } else { words } }

// Checks what holds for every chapter however it is set: every character on a line, in its order, and no line out of its column.
fn sound(laid: &Laid, size: u16, fonts: &mut Fonts) {
    for (index, shown) in laid.blocks.iter().enumerate() {
        let mut from = None;
        for line in lines_of(laid, index) {
            if let Some(from) = from { assert!(line.from >= from && shown.text[from..line.from].iter().all(|&ch| ch == ' ' || ch == breaking::SOFT), "{:?} left out", &shown.text[from..line.from]); }
            assert!(line.to > line.from || shown.text.is_empty() || line.from == shown.text.len() || shown.picture.is_some(), "an empty line in {:?}", shown.text);
            assert!(line.from == 0 || !shown.text.get(line.from).is_some_and(|&ch| mind::shape::mark(ch)), "a mark without its letter in {:?}", shown.text);
            from = Some(line.to);
            let sets = typeset::set(laid, &line, size, fonts);
            let end = sets.last().map_or(0, |set| set.x + set.advance);
            let room = (laid.width - line.indent.min(laid.width)) as i32 * PIXEL;
            // One character may be wider than the column; a line's first and last letters are measured beside their neighbours.
            assert!(shown.text[line.from..line.to].iter().filter(|&&ch| !mind::shape::mark(ch)).count() <= 1 || end <= room + PIXEL + size as i32 * PIXEL / 12, "{} of {} in {:?}", end, room, words_of(laid, &line));
            if line.wide > 0 && laid.shown(&line).any(|(_, ch)| ch == ' ') { assert!((end - line.wide as i32 * PIXEL).abs() <= 1, "an edge at {} of {}", end, line.wide * PIXEL as usize); }
        }
        if let Some(from) = from { assert!(shown.text[from..].iter().all(|&ch| ch == ' ' || ch == breaking::SOFT), "{:?} left out at the end", &shown.text[from..]); }
    }
}

#[test]
fn lines_reach_both_edges() {
    let (hyphens, mut fonts) = (Hyphens::new(), Fonts::new());
    let blocks: Vec<Block> = STORY.iter().map(|text| block(text)).collect();
    for (width, size) in [(550, 20), (300, 17), (900, 30), (415, 24)] {
        let laid = typeset::lay(&blocks, 0, (width, 600), size, &hyphens, &mut fonts);
        sound(&laid, size, &mut fonts);
        for index in 0..blocks.len() {
            let lines = lines_of(&laid, index);
            let (last, whole) = lines.split_last().unwrap();
            assert!(whole.iter().all(|line| line.indent + line.wide == width), "{lines:?}");
            assert!(last.wide == 0 || last.indent + last.wide == width);
            assert_eq!(lines.iter().map(|line| line.indent > 0).collect::<Vec<_>>(), (0..lines.len()).map(|i| i == 0).collect::<Vec<_>>(), "only the first is set in");
        }
    }
}

#[test]
fn spaces_are_near_their_own_width_and_few_words_are_broken() {
    let (hyphens, mut fonts) = (Hyphens::new(), Fonts::new());
    let blocks: Vec<Block> = STORY.iter().map(|text| block(text)).collect();
    let space = fonts.width(' ', Way { size: 20, ..Way::default() });
    let (mut all, mut broken, mut again, mut widest) = (0, 0, 0, 0);
    for width in (440..680).step_by(8) {
        let laid = typeset::lay(&blocks, 0, (width, 600), 20, &hyphens, &mut fonts);
        for line in laid.lines.iter().filter(|line| line.wide > 0) {
            let sets = typeset::set(&laid, line, 20, &mut fonts);
            // As wide as the font has them: some letters stand nearer to a space.
            let own = typeset::set(&laid, &Line { wide: 0, ..*line }, 20, &mut fonts);
            for (set, own) in sets.iter().zip(&own).filter(|(set, _)| laid.blocks[line.block].text.get(line.from + set.at) == Some(&' ')) {
                widest = widest.max(set.advance);
                assert!(own.advance - set.advance <= space / 3 + 2, "{} of {}", set.advance, own.advance);
            }
            all += 1;
        }
        let lines: Vec<&Line> = laid.lines.iter().collect();
        broken += lines.iter().filter(|line| line.hyphen).count();
        again += lines.windows(2).filter(|two| two[0].hyphen && two[1].hyphen).count();
        // A word is broken only where the rules of its language let it, and by more than a letter.
        for line in lines.iter().filter(|line| line.hyphen) {
            let text = &laid.blocks[line.block].text;
            let from = text[..line.to].iter().rposition(|ch| !ch.is_alphabetic()).map_or(0, |i| i + 1);
            let to = line.to + text[line.to..].iter().position(|ch| !ch.is_alphabetic()).unwrap_or(text.len() - line.to);
            assert!(hyphens.places(&text[from..to]).contains(&(line.to - from)), "{:?} at {}", text[from..to].iter().collect::<String>(), line.to - from);
        }
    }
    eprintln!("{all} lines, {broken} broken, {again} after another, the widest space {widest} of {space}");
    assert!(broken * 5 < 2 * all && again * 8 < all && widest <= 4 * space, "{all} lines, {broken} broken, {again} after another, the widest space {widest} of {space}");
}

#[test]
fn a_dash_and_a_number_stay_where_they_belong() {
    let (hyphens, mut fonts) = (Hyphens::new(), Fonts::new());
    let text = "— Да, — сказал он, — это маяк\u{A0}№\u{A0}7, северо-западный, и\u{A0}до него 12\u{A0}миль: см. https://example.org/lighthouse/north/west или спросите у смотрителя — он знает.";
    for width in 180..520 {
        let laid = typeset::lay(&[block(text)], 0, (width, 600), 15, &hyphens, &mut fonts);
        sound(&laid, 15, &mut fonts);
        let lines: Vec<String> = laid.lines.iter().map(|line| words_of(&laid, line)).collect();
        assert!(lines.iter().skip(1).all(|line| !line.starts_with('—') && !line.starts_with('\u{A0}')), "{lines:?}");
        assert!(!lines[0].trim_end().eq("—"), "{lines:?}");
        if width >= 300 { assert!(lines.iter().any(|line| line.contains("№\u{A0}7")) && lines.iter().any(|line| line.contains("12\u{A0}миль")), "{lines:?}"); }
    }
}

#[test]
fn titles_have_lines_of_a_length() {
    let (hyphens, mut fonts) = (Hyphens::new(), Fonts::new());
    let title = Block { look: Look::Title, ..block("О том, как смотритель поднялся на маяк") };
    let laid = typeset::lay(&[title, block(STORY[0])], 0, (551, 600), 20, &hyphens, &mut fonts);
    let lines = lines_of(&laid, 0);
    assert_eq!(lines.iter().map(|line| words_of(&laid, line)).collect::<Vec<_>>(), ["О том, как смотритель", "поднялся на маяк"]);
    // In the middle, and as high as whole lines of the text.
    for line in &lines { let end = typeset::set(&laid, line, 20, &mut fonts).last().map(|set| set.x + set.advance).unwrap() / PIXEL; assert!((551 - 2 * line.indent as i32 - end).abs() <= 2, "{line:?} {end}"); }
    let lead = typeset::Measures::new(20).lead;
    assert_eq!(lines.iter().map(|line| line.high).sum::<usize>() % lead, 0);
    assert!(laid.lines.iter().filter(|line| line.block == 1).all(|line| line.high == lead));
}

#[test]
fn verse_code_and_sides_keep_their_shape() {
    let (hyphens, mut fonts) = (Hyphens::new(), Fonts::new());
    let verse = Block { look: Look::Verse, inset: 2, ..block("Когда над морем медленно светало, и гасли звёзды в сером серебре") };
    let code = Block { fixed: true, indent: false, ..block("fn main() {   let x = 1; }") };
    let right = Block { align: Align::Right, indent: false, ..block("Из журнала маяка") };
    let middle = Block { align: Align::Middle, indent: false, ..block("посередине") };
    let laid = typeset::lay(&[verse, code, right, middle], 0, (420, 600), 20, &hyphens, &mut fonts);
    sound(&laid, 20, &mut fonts);
    let of = |index: usize| lines_of(&laid, index);
    assert!(of(0).len() == 2 && of(0)[1].indent > of(0)[0].indent && of(0).iter().all(|line| line.wide == 0 && !line.hyphen), "{:?}", of(0));
    let cell = fonts.width('0', Way { face: Face::Mono, size: 17, ..Way::default() });
    let sets = typeset::set(&laid, &of(1)[0], 20, &mut fonts);
    assert!(sets.iter().enumerate().all(|(i, set)| set.at == i && set.x == i as i32 * cell));
    for (index, share) in [(2, 1), (3, 2)] {
        let line = of(index)[0];
        let end = typeset::set(&laid, &line, 20, &mut fonts).last().map(|set| set.x + set.advance).unwrap() / PIXEL;
        assert!((line.indent as i32 * share + end - 420).abs() <= 2, "{line:?} {end}");
    }
}

#[test]
fn pages_hold_the_whole_book_and_are_gone_back_by() {
    let book = open(pilot());
    for (width, height, size) in [(1280, 800, 20), (640, 400, 18), (360, 760, 17), (720, 1650, 34), (200, 120, 60)] {
        let plan = plan(width, height, size, false);
        let mut pager = Pager::new();
        pager.set(&*book, plan.setting);
        let (mut starts, mut shown) = (vec![pager.place()], Vec::new());
        loop {
            let page = pager.page(&*book);
            for column in &page.columns {
                let high: usize = column.iter().map(|&spot| pager.line(&*book, spot).unwrap().high).sum();
                assert!(high <= plan.setting.rows || column.len() == 1, "{high} of {}", plan.setting.rows);
                // No title is left at a foot, away from its text.
                if let (Some(&last), Some(next)) = (column.last(), page.next) {
                    let titled = |pager: &mut Pager, spot: pages::Spot| { let line = pager.line(&*book, spot).unwrap(); line.kind == Kind::Text && matches!(pager.chapter(&*book, spot.chapter).blocks[line.block].look, Look::Title | Look::Subtitle) };
                    if height >= 400 && last.chapter == next.chapter && column.iter().any(|&spot| !titled(&mut pager, spot)) { assert!(!titled(&mut pager, last), "a title at the foot of a column of {width}x{height}"); }
                }
                shown.extend(column.iter().copied());
            }
            if !pager.next(&*book) { break; }
            starts.push(pager.place());
        }
        assert!(shown.windows(2).all(|two| two[0] < two[1]), "each line once and in order");
        // What is not shown is empty lines at the head of a page.
        for chapter in 0..book.chapters() {
            for (line, one) in pager.chapter(&*book, chapter).lines.clone().iter().enumerate() { assert!(one.kind == Kind::Blank || shown.binary_search(&pages::Spot { chapter, line }).is_ok(), "line {line} of {chapter}: {one:?}"); }
        }
        for start in starts.iter().rev().skip(1) { assert!(pager.previous(&*book) && pager.place() == *start); }
        assert!(!pager.previous(&*book));
        // From the end, without the way back known: to the start, no line left out.
        pager.end(&*book);
        assert_eq!(pager.thousandths(&*book), 1000);
        let mut was = pager.page(&*book).columns.concat()[0];
        while pager.previous(&*book) {
            let page = pager.page(&*book);
            // Empty lines above a page are on none.
            let next = page.next.unwrap();
            assert!(page.columns.concat()[0] < was && (next >= was || next.chapter == was.chapter && pager.chapter(&*book, was.chapter).lines[next.line..was.line].iter().all(|line| line.kind == Kind::Blank)), "{:?} {next:?} {was:?}", page.columns.concat()[0]);
            was = page.columns.concat()[0];
        }
        assert_eq!(pager.place(), Place::default());
    }
}

#[test]
fn a_place_stays_when_the_letters_change() {
    let book = open(pilot());
    let mut pager = Pager::new();
    pager.set(&*book, plan(1280, 800, 20, false).setting);
    pager.go(&*book, Place { chapter: 2, at: 700 });
    for size in SIZES { pager.set(&*book, plan(1280, 800, size, false).setting); assert_eq!(pager.place(), Place { chapter: 2, at: 700 }); assert!(pager.shows(&*book, Place { chapter: 2, at: 700 })); }
}

#[test]
fn links_pictures_and_marks_are_where_they_are_painted() {
    let book = open(pilot());
    let mut pager = Pager::new();
    pager.set(&*book, plan(1280, 800, 20, false).setting);
    pager.go(&*book, Place { chapter: 1, at: 0 });
    let paper = &PAPERS[0];
    let (mut notes, mut maps) = (0, 0);
    for _ in 0..3 {
        let place = pager.place();
        let (dots, painted) = painted(&*book, &mut pager, (1280, 800), 20, paper, &[place], None);
        for link in &painted.links {
            let page::Area { x, y, w, h } = link.area;
            let is = |colour: u32| (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))).filter(|&(x, y)| dots[y * 1280 + x] == colour).count();
            match book.follow(link.link) {
                book::Target::Note(..) => { notes += 1; assert_eq!(link.words, "[1]"); assert!(is(paper.link) > 10 && w < 40, "{:?}", link.area); assert_eq!(is(paper.ink), 0); }
                // The picture, and its words under it.
                book::Target::Picture => assert!(w == 160 && ["", "picture:"].contains(&link.words.as_str()) || link.words == "Карта берега", "{:?} {w}", link.words),
                _ => panic!("another link"),
            }
        }
        for one in &painted.drawn {
            maps += 1;
            assert_eq!((one.area.w, one.area.h, one.rows.clone()), (160, 96, 0..96));
            let own = picture::Picture::decode(&book.picture(one.link).unwrap(), 0, (160, 96), &mut || {}).unwrap();
            for y in 0..96 { assert_eq!(dots[(one.area.y + y) * 1280 + one.area.x..][..160], own.dots[y * 160..][..160]); }
        }
        // The page's own mark is beside its first line, and there is one.
        let marked: Vec<usize> = (0..dots.len()).filter(|&at| dots[at] == paper.mark).collect();
        assert!(!marked.is_empty() && marked.iter().all(|at| at % 1280 < 64), "{:?}", marked.first());
        assert!(pager.next(&*book));
    }
    assert!(notes >= 1 && maps >= 1, "{notes} notes, {maps} pictures");
}

#[test]
fn what_was_found_is_marked_whole() {
    let book = open(pilot());
    let mut pager = Pager::new();
    let hit = find::find(&*book, "под стеклянным куполом", Place::default(), false).unwrap().0;
    pager.set(&*book, plan(1280, 800, 20, false).setting);
    pager.show(&*book, hit.place);
    let (dots, _) = painted(&*book, &mut pager, (1280, 800), 20, &PAPERS[0], &[], Some(hit));
    let found = dots.iter().filter(|&&dot| dot == PAPERS[0].found).count();
    let without = painted(&*book, &mut pager, (1280, 800), 20, &PAPERS[0], &[], None).0;
    assert!(found > 2000 && !without.contains(&PAPERS[0].found), "{found}");
}

#[test]
fn what_a_font_lacks_comes_from_another() {
    let mut fonts = Fonts::new();
    let way = |_: usize| Way { size: 32, ..Way::default() };
    // PT Serif has no box drawing and no arrow; PT Mono has them; a square of the system's font neither.
    let text: Vec<char> = "а─→░²⁵\u{2009}б".chars().collect();
    let (sets, width) = fonts.set(&text, &way);
    assert_eq!(sets.iter().map(|set| set.at).collect::<Vec<_>>(), (0..text.len()).collect::<Vec<_>>());
    assert!(sets.windows(2).all(|two| two[0].x + two[0].advance == two[1].x) && sets.last().map(|last| last.x + last.advance) == Some(width));
    for (i, one) in sets.iter().enumerate() {
        let mut dots = vec![0xFF_FFFF; 64 * 64];
        fonts.draw(&mut Dots { dots: &mut dots, width: 64, height: 64 }, one, 16 * PIXEL - one.x, 48, 0);
        let dark: Vec<usize> = (0..dots.len()).filter(|&at| dots[at] != 0xFF_FFFF).map(|at| at / 64).collect();
        if text[i] == '\u{2009}' { assert!(dark.is_empty()); continue; }
        assert!(!dark.is_empty(), "{:?} is not drawn", text[i]);
        // Small figures stand above the line, and are of a height.
        if matches!(text[i], '²' | '⁵') { assert!(dark.iter().all(|&y| y < 42), "{:?} down to {:?}", text[i], dark.iter().max()); }
    }
    // Two different digits' heights: the one the font has and the one made of it.
    let high = |fonts: &mut Fonts, ch: char| { let one = fonts.set(&[ch], &way).0[0]; let mut dots = vec![0xFF_FFFF; 64 * 64]; fonts.draw(&mut Dots { dots: &mut dots, width: 64, height: 64 }, &one, 0, 48, 0); (0..dots.len()).find(|&at| dots[at] != 0xFF_FFFF).unwrap() / 64 };
    assert!(high(&mut fonts, '²').abs_diff(high(&mut fonts, '⁵')) <= 1);
}

#[test]
fn how_pages_look_is_kept() {
    let mut looks = Looks::default();
    assert!(looks.page && looks.size == 20 && looks.colours().name == "cream");
    assert!(looks.step(true) && looks.size == 22 && looks.step(false) && looks.step(false) && looks.size == 18);
    (looks.page, looks.paper) = (false, 2);
    assert_eq!(looks.text(), "{\"page\":0,\"own\":1,\"size\":18,\"paper\":\"night\",\"sheet\":\"white\"}\n");
    looks.sheet = 0;
    assert_eq!(Looks::read(looks.text().as_bytes()).unwrap(), looks);
    // What it does not know is passed over; what is broken is refused.
    assert_eq!(Looks::read(b"{\"size\":19,\"paper\":\"blue\",\"more\":[1,{\"a\":2}]}").unwrap(), Looks::default());
    for cut in 0..looks.text().len() - 2 { assert!(Looks::read(&looks.text().as_bytes()[..cut]).is_err(), "{cut}"); }
    while looks.step(true) {}
    assert_eq!(looks.size, *SIZES.last().unwrap());
    while looks.step(false) {}
    assert_eq!(looks.size, SIZES[0]);
}

#[test]
fn any_screen_and_any_size_will_do() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let books = [open(pilot()), open(std::fs::read("tests/data/read/pilot.doc").unwrap()), open(STORY.join("\n\n").into_bytes()), open(Vec::from("─── ░▒▓ ".repeat(40).as_bytes())), open("слово".repeat(200).into_bytes()), open("и\u{306}е\u{301}ffi".repeat(90).into_bytes())];
    let mut pager = Pager::new();
    let rounds = if std::env::var_os("MIND_LONG").is_some() { 6000 } else { 250 };
    for _ in 0..rounds {
        let book = &*books[random.below(books.len())];
        let mut side = |most: usize| { let most = if random.below(3) == 0 { 60 } else { most }; 1 + random.below(most) };
        let (width, height) = (side(1400), side(900));
        let size = SIZES[random.below(SIZES.len())];
        pager.set(book, plan(width, height, size, book.lines() == book::Lines::AsIs).setting);
        let to = random.below(1001);
        pager.go_thousandths(book, to);
        let (dots, painted) = painted(book, &mut pager, (width, height), size, &PAPERS[random.below(3)], &[Place::default()], None);
        assert_eq!(dots.len(), width * height);
        assert!(painted.bar.end <= width && painted.menu <= width, "{:?} {} of {width}", painted.bar, painted.menu);
        for _ in 0..3 { if random.below(2) == 0 { pager.next(book); } else { pager.previous(book); } }
        pager.scroll(book, random.below(9) as isize - 4);
        if random.below(4) == 0 {
            let laid = { let chapter = pager.place().chapter; let (blocks, length) = book.chapter(chapter); let Setting { width, rows, .. } = pager.setting(); let fonts = pager.fonts(); let mut fonts = fonts.borrow_mut(); let laid = typeset::lay(&blocks, length, (width, rows), size, &Hyphens::new(), &mut fonts); sound(&laid, size, &mut fonts); laid };
            assert!(laid.lines.windows(2).all(|two| two[0].at <= two[1].at));
        }
    }
}

// An EPUB file of one chapter with a sheet, and files beside them.
fn epub(sheet: &str, body: &str, identifiers: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = deflate::Archive::new(None);
    let chapter = format!("<html xmlns='http://www.w3.org/1999/xhtml'><head><link rel='stylesheet' href='css/a.css'/></head><body>{body}</body></html>");
    let package = format!("<package xmlns='http://www.idpf.org/2007/opf' version='3.0' unique-identifier='own'><metadata xmlns:dc='http://purl.org/dc/elements/1.1/'>{identifiers}</metadata><manifest><item id='a' href='a.xhtml' media-type='application/xhtml+xml'/></manifest><spine><itemref idref='a'/></spine></package>");
    let own: [(&str, &[u8]); 5] = [("mimetype", b"application/epub+zip"), ("META-INF/container.xml", b"<container><rootfiles><rootfile full-path='OPS/a.opf'/></rootfiles></container>"), ("OPS/a.opf", package.as_bytes()), ("OPS/a.xhtml", chapter.as_bytes()), ("OPS/css/a.css", sheet.as_bytes())];
    for (name, bytes) in own.iter().chain(files) { out.file(name, *name != "mimetype"); out.write(bytes); }
    out.finish()
}
fn ours(name: &str) -> Vec<u8> { std::fs::read(format!("third_party/fonts/{name}.ttf")).unwrap() }
fn brought(family: &str, more: &str, src: &str) -> String { format!("@font-face {{ font-family: {family}; {more}; src: {src} }}\n") }
// The first page of a book, what was said of its fonts, and the advances of the first line's glyphs.
fn first(bytes: Vec<u8>, own: bool) -> (Vec<u32>, Vec<String>, Vec<i32>) {
    let (book, mut pager) = (open(bytes), Pager::new());
    pager.use_own(own);
    pager.set(&*book, plan(900, 600, 20, false).setting);
    let page = painted(&*book, &mut pager, (900, 600), 20, &PAPERS[1], &[], None).0;
    let (said, fonts) = (pager.said(), pager.fonts());
    let laid = pager.chapter(&*book, 0);
    let line = laid.lines.iter().position(|line| line.kind == Kind::Text).unwrap();
    let sets = typeset::set(laid, &laid.lines[line], 20, &mut fonts.borrow_mut());
    (page, said, sets.iter().map(|set| set.advance).collect())
}
// The same in one of our own fonts.
fn as_ours(text: &str, face: Face) -> Vec<i32> { Fonts::new().set(&text.chars().collect::<Vec<_>>(), &|_| Way { face, size: 20, ..Way::default() }).0.iter().map(|set| set.advance).collect() }

#[test]
fn a_book_is_set_in_the_fonts_it_brings() {
    let (serif, italic, bold, mono) = (ours("PTSerif-Regular"), ours("PTSerif-Italic"), ours("PTSerif-Bold"), ours("PTMono-Regular"));
    let files: [(&str, &[u8]); 4] = [("OPS/fonts/one.ttf", &bold), ("OPS/fonts/two.ttf", &italic), ("OPS/fonts/mono.ttf", &mono), ("OPS/fonts/three.ttf", &serif)];
    let text = "Туман над маяком";
    let made = |sheet: &str, body: &str| epub(sheet, body, "", &files);
    let one = brought("\"Печать Маяка\"", "font-weight: normal", "url('../fonts/one.ttf') format('truetype')");
    let body = |sheet: &str| format!("{one}{sheet}");
    let plain = first(made("", &format!("<p>{text}</p>")), true);
    assert!(plain.1.is_empty() && plain.2 == as_ours(text, Face::Plain));
    // A family is known whatever the case of its name, and the ways a sheet names it.
    for sheet in ["body { font-family: 'печать маяка', serif }".replace('п', "П").replace("маяка", "Маяка"), "p { font: italic bold 12px/1.5 \"Печать Маяка\", serif; font-style: normal; font-weight: 400 }".into(), "p { font-family: Nowhere, Печать Маяка }".into()] {
        let (page, said, wide) = first(made(&body(&sheet), &format!("<p>{text}</p>")), true);
        assert_eq!(wide, as_ours(text, Face::Bold), "{sheet}");
        assert_eq!(said, [format!("FONT 1 OF 1 OF THE BOOK (400): {} BYTES", bold.len())]);
        assert!(page != plain.0);
    }
    // Ours, when the reader wants them: not one file is read.
    let refused = first(made(&body("body { font-family: 'Печать Маяка' }"), &format!("<p>{text}</p>")), false);
    assert!(refused.0 == plain.0 && refused.1.is_empty());
    // A name no font has, a generic one, and one taken back.
    for sheet in ["p { font-family: Nowhere, serif }", "body { font-family: 'Печать Маяка' } p { font-family: serif }"] { assert!(first(made(&body(sheet), &format!("<p>{text}</p>")), true).0 == plain.0, "{sheet}"); }
    assert_eq!(first(made(&body("body { font-family: 'Печать Маяка' } p { font-family: inherit }"), &format!("<p>{text}</p>")), true).2, as_ours(text, Face::Bold));
    // Of its faces only those a text asks for are read, and the nearest is taken.
    let two = brought("'Печать Маяка'", "font-style: italic; font-weight: 300", "local('x'), url(../fonts/lost.ttf), url(../fonts/two.ttf)");
    let sheet = body(&format!("{two}body {{ font-family: 'Печать Маяка' }}"));
    let (_, said, _) = first(made(&sheet, &format!("<p>{text}</p>")), true);
    assert_eq!(said.len(), 1);
    let (_, said, wide) = first(made(&sheet, &format!("<p><i>{text}</i></p>")), true);
    assert_eq!((said, wide), (vec![format!("FONT 2 OF 2 OF THE BOOK (300, SLANTED): {} BYTES", italic.len())], as_ours(text, Face::Italic)));
    // What its fonts do not have is made: letters as wide, but leant or bold.
    let of = |body: &str| first(made(&format!("{one}body {{ font-family: 'Печать Маяка' }}"), body), true);
    let pages = [of(&format!("<p>{text}</p>")), of(&format!("<p><i>{text}</i></p>")), of(&format!("<p><b>{text}</b></p>")), of(&format!("<p><b><i>{text}</i></b></p>"))];
    for (i, page) in pages.iter().enumerate() { assert!(page.2 == pages[0].2 && page.1.len() == 1 && pages[..i].iter().all(|other| other.0 != page.0), "{i}"); }
    let ink = |page: &[u32]| page.iter().map(|dot| 255 - (dot & 255) as u64).sum::<u64>();
    assert!(ink(&pages[2].0) > ink(&pages[0].0) * 11 / 10 && ink(&pages[1].0).abs_diff(ink(&pages[0].0)) < ink(&pages[0].0) / 50);
    // Two files of one face have different letters; what neither has is ours.
    let split = brought("Two", "", "url(../fonts/half.ttf)") + &brought("Two", "", "url(../fonts/mono.ttf)") + "p { font-family: Two }";
    let mut half = bold.clone();
    let cmap = (0..u16::from_be_bytes([half[4], half[5]]) as usize).map(|i| 12 + 16 * i).find(|&at| &half[at..at + 4] == b"cmap").unwrap();
    half[cmap] = b'x';
    let mut halves = files.to_vec();
    halves.push(("OPS/fonts/half.ttf", &half));
    let (_, said, wide) = first(epub(&split, &format!("<p>{text}</p>"), "", &halves), true);
    assert_eq!((said.len(), wide), (2, as_ours(text, Face::Mono)));
    // A program keeps its columns: a font of its own is taken only if all its letters are of a width.
    let code = |family: &str| first(made(&format!("{}{}pre {{ font-family: {family} }} body {{ font-family: Even }}", brought("Even", "", "url(../fonts/mono.ttf)"), brought("Odd", "", "url(../fonts/one.ttf)")), "<pre>if a { b }</pre>"), true);
    assert!(code("Even").1.len() == 1 && code("monospace").1.is_empty() && code("Odd").0 == code("monospace").0);
}

#[test]
fn hidden_and_packed_fonts_are_opened() {
    let (text, bold) = ("Туман над маяком", ours("PTSerif-Bold"));
    let sheet = brought("Own", "", "url(../fonts/one.ttf)") + "body { font-family: Own }";
    let wide = as_ours(text, Face::Bold);
    let book = |font: &[u8], algorithm: &str, names: &str| {
        let hidden = format!("<encryption xmlns:enc='http://www.w3.org/2001/04/xmlenc#'><enc:EncryptedData><enc:EncryptionMethod Algorithm='{algorithm}'/><enc:CipherData><enc:CipherReference URI='OPS/fonts/one.ttf'/></enc:CipherData></enc:EncryptedData></encryption>");
        let files: [(&str, &[u8]); 2] = [("OPS/fonts/one.ttf", font), ("META-INF/encryption.xml", hidden.as_bytes())];
        first(epub(&sheet, &format!("<p>{text}</p>"), names, &files[..1 + !algorithm.is_empty() as usize]), true)
    };
    let turned = |key: &[u8], most: usize| -> Vec<u8> { bold.iter().enumerate().map(|(i, byte)| if i < most { byte ^ key[i % key.len()] } else { *byte }).collect() };
    // The sum of "urn:uuid:01234567-89ab-cdef-0123-456789abcdef", as sha1sum tells it.
    let sum: Vec<u8> = (0..20).map(|i| u8::from_str_radix(&"79e26e1c4f54200ad4e45a8134d99937af3c7eee"[2 * i..2 * i + 2], 16).unwrap()).collect();
    let names = "<dc:identifier id='other'>978-5-00</dc:identifier><dc:identifier id='own'> urn:uuid:01234567-89ab-cdef-\n0123-456789abcdef </dc:identifier>";
    let (epub_way, adobe_way) = ("http://www.idpf.org/2008/embedding", "http://ns.adobe.com/pdf/enc#RC");
    let uuid: Vec<u8> = [0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF].repeat(2);
    assert_eq!(book(&turned(&sum, 1040), epub_way, names).2, wide);
    assert_eq!(book(&turned(&uuid, 1024), adobe_way, "<dc:identifier>urn:uuid:01234567-89AB-CDEF-0123-456789ABCDEF</dc:identifier>").2, wide);
    // One that is said to be hidden and is not; one hidden by a name that is not there.
    assert_eq!(book(&bold, epub_way, names).2, wide);
    let (_, said, own) = book(&turned(&sum, 1040), epub_way, "<dc:identifier id='own'>another</dc:identifier>");
    assert_eq!((said, own), (vec![String::from("FONT 1 OF 1 OF THE BOOK (400) IS HIDDEN, AND NOT BY A NAME OF THE BOOK")], as_ours(text, Face::Plain)));

    let packed = packed(&bold);
    assert!(packed.len() < bold.len() * 3 / 4 && opentype::unpacked(&packed, 1 << 20).unwrap().len() == bold.len().next_multiple_of(4));
    assert_eq!(book(&packed, "", "").2, wide);
    for (bytes, why) in [(&b"wOF2 and more"[..], "IS PACKED FOR THE WEB ANOTHER WAY (WOFF2)"), (&packed[..packed.len() / 2], "IS PACKED FOR THE WEB, AND IS DAMAGED"), (b"<html>", "IS NO TRUETYPE OR OPENTYPE FONT"), (&bold[..200], "IS DAMAGED, OR OF A KIND NOT READ HERE"), (&vec![0; (8 << 20) + 1], "IS LARGER THAN 8 MB")] {
        let (_, said, own) = book(bytes, "", "");
        assert_eq!((said, own), (vec![format!("FONT 1 OF 1 OF THE BOOK (400) {why}")], as_ours(text, Face::Plain)));
    }
    assert_eq!(first(epub(&sheet, "<p>a</p>", "", &[]), true).1, ["FONT 1 OF 1 OF THE BOOK (400) IS NOT IN THE BOOK"]);
    // A list that promises more than there is, or more than is taken.
    for (at, byte) in (0..packed.len().min(400)).flat_map(|at| [(at, 0xFF), (at, 0x7F), (at, 0)]) { let mut bad = packed.clone(); bad[at] = byte; if let Ok(font) = opentype::unpacked(&bad, 1 << 20) { assert!(font.len() <= (1 << 20) + 3); let _ = opentype::Font::new(font, 0); } }
    for cut in (0..packed.len()).step_by(97) { assert!(opentype::unpacked(&packed[..cut], 1 << 20).is_err()); }
}

// A font as WOFF has it, each table packed if it is smaller so.
fn packed(font: &[u8]) -> Vec<u8> {
    let long = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().unwrap());
    let count = u16::from_be_bytes([font[4], font[5]]) as usize;
    let (mut list, mut tables) = (Vec::new(), Vec::new());
    for at in (0..count).map(|i| 12 + 16 * i) {
        let table = &font[long(at + 8) as usize..][..long(at + 12) as usize];
        let mut small = vec![0x78, 0x9C];
        let mut packing = deflate::Deflate::new();
        packing.write(table, &mut small);
        packing.finish(&mut small);
        let (a, b) = table.iter().fold((1u32, 0u32), |(a, b), &byte| { let a = (a + byte as u32) % 65521; (a, (a + b) % 65521) });
        small.extend((b << 16 | a).to_be_bytes());
        let kept = if small.len() < table.len() { &small[..] } else { table };
        list.extend_from_slice(&font[at..at + 4]);
        for n in [44 + 20 * count + tables.len(), kept.len(), table.len(), long(at + 4) as usize] { list.extend((n as u32).to_be_bytes()); }
        tables.extend_from_slice(kept);
        tables.resize(tables.len().next_multiple_of(4), 0);
    }
    let mut out = b"wOFF".to_vec();
    out.extend_from_slice(&font[..4]);
    out.extend(((44 + list.len() + tables.len()) as u32).to_be_bytes());
    out.extend((count as u16).to_be_bytes());
    out.resize(44, 0);
    [out, list, tables].concat()
}

/// The pages QEMU's check compares the screen with: tests/data/read/page.fb2 and the sums of their dots. To write them
/// again after a change: MIND_WRITE=1; MIND_PICTURES=<directory> writes the pages themselves.
#[test]
fn pages_are_painted_as_they_were() {
    let kept = |name: &str, bytes: &[u8]| {
        let path = format!("tests/data/read/{name}");
        if std::env::var_os("MIND_WRITE").is_some() { std::fs::write(&path, bytes).unwrap(); }
        assert!(std::fs::read(&path).unwrap() == bytes, "{path} is another file");
    };
    let bytes = pilot();
    kept("page.fb2", &bytes);
    let book = open(bytes);
    let mut sums = String::new();
    for (name, screen, size, paper, turned) in [("first", (1280, 800), 20, 0, 0), ("second", (1280, 800), 20, 0, 1), ("third", (1280, 800), 20, 0, 2), ("larger", (1280, 800), 22, 0, 2), ("white", (1280, 800), 22, 1, 2), ("night", (1280, 800), 22, 2, 2), ("small", (640, 400), 18, 1, 1), ("phone", (360, 760), 17, 2, 1), ("poster", (720, 1650), 34, 0, 1)] {
        // The page is turned in letters of 20, as in the check; the place stays when they change.
        let mut pager = Pager::new();
        pager.set(&*book, plan(1280, 800, 20, false).setting);
        for _ in 0..turned { assert!(pager.next(&*book)); }
        let (dots, _) = painted(&*book, &mut pager, screen, size, &PAPERS[paper], &[], None);
        picture(name, &dots, screen.0);
        sums += &format!("{name} {} {} {}\n", screen.0, screen.1, summed(&dots));
    }
    // The book of tests/data/read/fonts in the fonts it brings, and in ours. Here they are as they are; QEMU's check hides two
    // of them and packs the third, by code of its own.
    let part = |name: &str| std::fs::read(format!("tests/data/read/fonts/{name}")).unwrap();
    let (bold, slanted, mono) = (ours("PTSerif-Bold"), ours("PTSerif-BoldItalic"), ours("PTMono-Regular"));
    let mut out = deflate::Archive::new(None);
    out.file("mimetype", false);
    out.write(b"application/epub+zip");
    for (name, bytes) in [("META-INF/container.xml", &part("container.xml")), ("OPS/book.opf", &part("book.opf")), ("OPS/book.css", &part("book.css")), ("OPS/page.xhtml", &part("page.xhtml")), ("OPS/fonts/bold.ttf", &bold), ("OPS/fonts/slanted.woff", &slanted), ("OPS/fonts/mono.ttf", &mono)] { out.file(name, true); out.write(bytes); }
    let book = open(out.finish());
    for (name, own) in [("own", true), ("ours", false)] {
        let mut pager = Pager::new();
        pager.use_own(own);
        pager.set(&*book, plan(1280, 800, 20, false).setting);
        let (dots, _) = painted(&*book, &mut pager, (1280, 800), 20, &PAPERS[0], &[], None);
        assert_eq!(pager.said().len(), if own { 3 } else { 0 });
        picture(name, &dots, 1280);
        sums += &format!("{name} 1280 800 {}\n", summed(&dots));
    }
    kept("pages.txt", sums.as_bytes());
}
fn summed(dots: &[u32]) -> String {
    let rgb: Vec<u8> = dots.iter().flat_map(|dot| [(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8]).collect();
    sha256::digest(&rgb).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
#[ignore]
fn how_fast() {
    let blocks: Vec<Block> = STORY.iter().cycle().take(600).map(|text| block(text)).collect();
    let (hyphens, mut fonts) = (Hyphens::new(), Fonts::new());
    let characters: usize = blocks.iter().map(|block| block.text.chars().count()).sum();
    let start = std::time::Instant::now();
    let laid = typeset::lay(&blocks, 0, (551, 640), 20, &hyphens, &mut fonts);
    eprintln!("{characters} characters in {} lines: {:?}", laid.lines.len(), start.elapsed());
    let book = open(pilot());
    let mut pager = Pager::new();
    for name in ["the first page", "the same page"] {
        let start = std::time::Instant::now();
        painted(&*book, &mut pager, (1280, 800), 20, &PAPERS[0], &[], None);
        eprintln!("{name}: {:?}", start.elapsed());
    }
}
