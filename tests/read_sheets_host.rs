//! Host tests of the pages of PDF files on `read`'s screen (266-APP-0331): the strip they lie on, sizes and turns, what is drawn
//! and what is kept of it, links, contents and papers, and screens painted dot by dot.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/read_sheets_host.rs -o <out> && <out>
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
#[path = "../libmind/src/metafile/mod.rs"]
mod metafile;
#[allow(dead_code)]
#[path = "../libmind/src/outline.rs"]
mod outline;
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

#[allow(dead_code)]
#[path = "../libmind/src/md5.rs"]
mod md5;
#[allow(dead_code)]
#[path = "../libmind/src/voice"]
mod voice { pub mod math; }
#[allow(dead_code)]
#[path = "../read/src/pdf/mod.rs"]
mod pdf;
#[allow(dead_code)]
#[path = "../read/src/reflow.rs"]
mod reflow;
#[allow(dead_code)]
#[path = "../read/src/sheets.rs"]
mod sheets;

use book::{Book, Look, Place, Target as Leads, Tone};
use faces::{Dots, Fonts};
use page::{low, Painted, PAPERS};
use pages::Pager;
use pdf::pages::{Document, Spot, Target};
use reflow::{Reflowed, Whole};
use sheets::{titled, tinted, Piece, Sheets, Zoom, PERCENTS};

/// tests/data/read/pdf/sheets.pdf: a cover, contents, five chapters; the seventh page lies on its side.
fn sheets(zoom: Zoom) -> Sheets { Sheets::new(Document::open(std::fs::read("tests/data/read/pdf/sheets.pdf").unwrap(), b"").unwrap(), zoom, 0) }

/// Pages of these sizes, in points, with nothing on them.
fn blank(sizes: &[(usize, usize)]) -> Document {
    let kids: String = (0..sizes.len()).map(|nth| format!("{} 0 R ", nth + 3)).collect();
    let mut out = format!("%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Count {} /Kids [{kids}] >> endobj\n", sizes.len());
    for (nth, (w, h)) in sizes.iter().enumerate() { out += &format!("{} 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] >> endobj\n", nth + 3); }
    Document::open((out + "trailer << /Root 1 0 R >>\n").into_bytes(), b"").unwrap()
}

fn painted(sheets: &mut Sheets, (width, height): (usize, usize), paper: usize, marks: &[Place], said: &str) -> (Vec<u32>, Painted) {
    let foot = low(width, height, 20);
    sheets.resize((width, foot.y));
    let mut dots = vec![0; width * height];
    let mut once = |sheets: &mut Sheets| sheets.paint(&mut Dots { dots: &mut dots, width, height }, &mut Fonts::new(), foot, 20, &PAPERS[paper], &mut marks.iter().copied(), said);
    once(sheets);
    while let Some(piece) = sheets.missing(false) { assert_eq!(sheets.draw(piece, &|| true), (true, vec![])); once(sheets); }
    let painted = once(sheets);
    assert!(dots.iter().all(|dot| dot >> 24 == 0));
    (dots, painted)
}

fn picture(name: &str, dots: &[u32], width: usize) {
    let Some(directory) = std::env::var_os("MIND_PICTURES") else { return };
    let mut out = format!("P6\n{width} {}\n255\n", dots.len() / width).into_bytes();
    out.extend(dots.iter().flat_map(|dot| [(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8]));
    std::fs::write(std::path::Path::new(&directory).join(format!("{name}.ppm")), out).unwrap();
}

#[test]
fn screens_go_on_from_page_to_page() {
    // A4 on 1280 dots: 1.75 dots a point, 1041 x 1473.
    let mut book = sheets(Zoom::Auto);
    assert!(book.resize((1280, 772)) && !book.resize((1280, 772)));
    assert_eq!((book.count(), book.percent(), book.place(), book.thousandths()), (8, 131, Place::default(), 0));
    let sights = |book: &Sheets| book.sights(false).iter().map(|one| (one.page, one.x, one.y, one.size)).collect::<Vec<_>>();
    assert_eq!(sights(&book), [(0, 119, 0, (1042, 1473))]);
    // To the end of the page, to the next one's beginning, and so on to the end: nothing is passed over.
    let mut seen = vec![0i64];
    let mut places = vec![book.place()];
    while book.next() { seen.push(sights(&book)[0].2); places.push(book.place()); assert!(places.len() < 40); }
    assert_eq!(&places[..4], &[Place { chapter: 0, at: 0 }, Place { chapter: 0, at: 4758 }, Place { chapter: 1, at: 0 }, Place { chapter: 1, at: 4758 }]);
    // The page on its side is 1280 dots wide, 905 high.
    assert_eq!((book.thousandths(), places.len()), (1000, 16));
    assert!(places.contains(&Place { chapter: 6, at: 0 }) && !book.next());
    // Back the same way.
    let mut back = vec![book.place()];
    while book.previous() { back.push(book.place()); assert!(back.len() < 40); }
    back.reverse();
    assert_eq!(back, places);
    // By lines and dots.
    assert!(!book.scroll(-1) && book.scroll(1500) && sights(&book) == [(1, 119, -17, (1042, 1473))]);
    book.go(Place { chapter: 3, at: 5000 });
    assert_eq!((book.place(), sights(&book)[0].2), (Place { chapter: 3, at: 5003 }, -737));
    assert!(!book.is_wide() && !book.aside(10));
    book.go_thousandths(500);
    assert_eq!(book.thousandths(), 500);
    // A place that is no more: a file is what it is known by, but what is kept of it may be damaged.
    book.go(Place { chapter: 99, at: usize::MAX });
    assert_eq!(book.thousandths(), 1000);
}

#[test]
fn pages_have_the_size_and_the_turn_that_is_asked_for() {
    let mut book = sheets(Zoom::Auto);
    book.resize((1280, 772));
    book.go(Place { chapter: 3, at: 5000 });
    let mut steps = vec![];
    while book.step(true) { steps.push(book.percent()); assert_eq!(book.place().chapter, 3); }
    assert_eq!(steps, [150, 175, 200, 250, 300, 400, 600, 800]);
    assert!(book.is_wide() && book.place().at.abs_diff(5000) < 20);
    // Over to the right as far as the page goes, and not further.
    let wide = book.sights(false)[0];
    while book.aside(book.wide_step()) {}
    assert_eq!((wide.size.0, book.sights(false)[0].x), (6350, 1280 - 6350));
    while book.step(false) {}
    assert_eq!((book.percent(), book.zoom(), book.is_wide(), book.sights(false).len()), (25, Zoom::Percent(25), false, 4));
    book.set(Zoom::Width, 0);
    assert_eq!((book.percent(), book.sights(false)[0].size), (161, (1280, 1810)));
    // Whole: the cover alone, then two and two; the one on its side beside its neighbour is as wide as the other.
    book.set(Zoom::Whole, 0);
    book.go(Place::default());
    let rows = |book: &mut Sheets| { let mut all = vec![book.current()]; while book.next() { all.push(book.current()); assert!(all.len() < 20); } all };
    assert_eq!(rows(&mut book), [0..1, 1..3, 3..5, 5..7, 7..8]);
    book.go(Place { chapter: 1, at: 0 });
    let sights: Vec<_> = book.sights(false).iter().map(|one| (one.page, one.x, one.y, one.size)).collect();
    assert_eq!(sights, [(1, 89, 0, (546, 772)), (2, 645, 0, (546, 772))]);
    // On a narrow screen one by one, and turned by a quarter again as many as fit.
    book.resize((500, 700));
    book.go(Place::default());
    assert_eq!(rows(&mut book).len(), 8);
    book.set(Zoom::Auto, 1);
    assert_eq!((book.turn(), book.sights(false).last().unwrap().size), (1, (500, 354)));
    for (name, zoom) in [("auto", Some(Zoom::Auto)), ("whole", Some(Zoom::Whole)), ("width", Some(Zoom::Width)), ("125", Some(Zoom::Percent(125))), ("126", None), ("", None)] { assert_eq!(Zoom::named(name), zoom); if let Some(zoom) = zoom { assert_eq!(zoom.name(), name); } }
    assert!(PERCENTS.windows(2).all(|two| two[0] < two[1]));
}

#[test]
fn odd_pages_and_screens() {
    // A dot, a ribbon, a poster: no size is a panic, and every page can be come to from its neighbour.
    for zoom in [Zoom::Auto, Zoom::Width, Zoom::Whole, Zoom::Percent(25), Zoom::Percent(800)] {
        for screen in [(1, 1), (7, 900), (320, 200), (3840, 2160)] {
            for turn in 0..4 {
                let mut book = Sheets::new(blank(&[(1, 1), (14400, 3), (3, 14400), (595, 842), (14400, 14400)]), zoom, turn);
                book.resize(screen);
                let mut seen = vec![false; 5];
                for _ in 0..200_000 { for one in book.sights(false) { seen[one.page] = true; } if !book.next() { break; } if zoom == Zoom::Percent(800) && screen.1 < 100 { seen = vec![true; 5]; break; } }
                assert!(seen.iter().all(|&seen| seen), "{zoom:?} {screen:?} {turn}: {seen:?}");
                for ahead in [false, true] { if let Some(piece) = book.missing(ahead) { let [a, b, c, d] = piece.area; assert!(a < c && b < d && (c - a) as usize * (d - b) as usize <= 5 << 19, "{piece:?}"); } }
                while book.previous() { if screen.1 < 100 { break; } }
                book.go_thousandths(1000);
                assert_eq!(book.thousandths(), 1000);
            }
        }
    }
    let mut one = Sheets::new(blank(&[(300, 300)]), Zoom::Whole, 0);
    one.resize((1000, 500));
    assert!(!one.next() && !one.previous() && one.sights(false).len() == 1 && one.sights(true).is_empty() && one.titled(Place::default()).is_empty());
    let mut two = Sheets::new(blank(&[(300, 300), (300, 300)]), Zoom::Whole, 0);
    two.resize((1100, 500));
    assert_eq!(two.sights(false).len(), 2);
}

#[test]
fn what_was_drawn_is_kept_within_bounds() {
    let mut book = sheets(Zoom::Auto);
    painted(&mut book, (1280, 800), 1, &[], "");
    // The screen below is drawn ahead, and then nothing is missing there.
    let mut ahead = vec![];
    while let Some(piece) = book.missing(true) { ahead.push(piece.page); assert!(book.draw(piece, &|| true).0); }
    assert_eq!(ahead, [1]);
    book.next();
    book.next();
    assert!(book.missing(false).is_none());
    // All pages one after another: the last is there, the first is let go; one that is not wanted is not kept.
    for _ in 0..12 { painted(&mut book, (1280, 800), 1, &[], ""); book.next(); }
    book.go(Place { chapter: 2, at: 0 });
    let piece = book.missing(false).unwrap();
    assert_eq!((piece.page, piece.area), (2, [0, 0, 1042, 1473]));
    assert_eq!(book.draw(piece, &|| false).0, false);
    assert_eq!(book.missing(false), Some(piece));
    // A large page is drawn in squares, those in sight.
    book.set(Zoom::Percent(400), 0);
    book.go(Place { chapter: 2, at: 0 });
    let mut squares: Vec<Piece> = vec![];
    painted(&mut book, (1280, 800), 1, &[], "");
    book.scroll(700);
    while let Some(piece) = book.missing(false) { squares.push(piece); assert!(squares.len() < 9 && book.draw(piece, &|| true).0); }
    assert_eq!(squares.iter().map(|piece| piece.area).collect::<Vec<_>>(), [[0, 1024, 1024, 2048], [1024, 1024, 2048, 2048], [2048, 1024, 3072, 2048]]);
}

#[test]
fn squares_are_the_page_they_are_cut_from() {
    // A page drawn whole and the same drawn in squares: the same dots.
    let whole = { let mut book = sheets(Zoom::Percent(200)); painted(&mut book, (1587, 2300), 1, &[], ""); book.go(Place { chapter: 4, at: 0 }); painted(&mut book, (1587, 2300), 1, &[], "").0 };
    let mut book = sheets(Zoom::Percent(200));
    book.resize((1587, 700));
    book.go(Place { chapter: 4, at: 0 });
    let piece = book.missing(false).unwrap();
    assert_eq!(piece.size, (1587, 2245));
    let (page, scale) = (&book.book.pages[4], 200.0 / 72.0 * 0.96);
    let mut store = pdf::draw::Store::default();
    let mut dots = 0;
    for y in 0..3 { for x in 0..2 {
        let area = [x * 1024, y * 1024, ((x + 1) * 1024).min(1587), ((y + 1) * 1024).min(2245)];
        let layer = pdf::draw::page(&book.book.file, page, scale, area, &mut store, &|| true).0;
        for y in area[1]..area[3] { for x in area[0]..area[2] { dots += (layer.row(y)[(x - area[0]) as usize] & 0xFF_FFFF != whole[y as usize * 1587 + x as usize]) as usize; } }
    } }
    assert_eq!(dots, 0);
}

#[test]
fn contents_links_and_titles() {
    let mut book = sheets(Zoom::Auto);
    assert_eq!(book.contents.iter().map(|one| (one.title.as_str(), one.place.unwrap().page)).collect::<Vec<_>>(), [("Как устроена страница", 2), ("What a page is made of", 3), ("Таблица размеров", 4), ("The page on its side", 6), ("Последняя глава", 7)]);
    assert_eq!((book.nearest(Place::default()), book.titled(Place { chapter: 5, at: 0 }), book.nearest(Place { chapter: 7, at: 1 })), (None, "Таблица размеров", Some(4)));
    // The links of the page of contents, where they are on the screen.
    book.resize((1280, 772));
    book.go(Place { chapter: 1, at: 0 });
    let (_, shown) = painted(&mut book, (1280, 800), 1, &[], "");
    assert_eq!(shown.links.iter().map(|one| one.words.as_str()).collect::<Vec<_>>(), ["page 3", "page 4", "page 5", "page 7", "page 8", "https://www.iso.org/standard/51502.html"]);
    let area = shown.links[0].area;
    assert!((220..240).contains(&area.x) && (170..190).contains(&area.y) && (180..240).contains(&area.w) && (15..32).contains(&area.h), "{area:?}");
    assert_eq!(book.follow(shown.links[5].link), Some(&Target::Outside("https://www.iso.org/standard/51502.html".into())));
    let Some(&Target::Spot(spot)) = book.follow(shown.links[2].link) else { panic!() };
    book.go_to(spot);
    // The heading is near the top, a little below it.
    assert!(book.place().chapter == 4 && book.place().at < 1000, "{:?}", book.place());
    assert_eq!((book.follow(usize::MAX), book.follow(0)), (None, None));
    book.go_to(Spot { page: 7, top: Some(-1e9) });
    book.go_to(Spot { page: 70, top: None });
    // Turned, the links go with the page.
    book.set(Zoom::Whole, 1);
    book.go(Place { chapter: 1, at: 0 });
    let turned = painted(&mut book, (1280, 800), 1, &[], "").1.links[0].area;
    assert!(turned.h > turned.w * 5);
    for title in ["Microsoft Word - Отчёт.doc", "отчёт.PDF", "untitled", "Untitled-1", "Документ1", "Document 2", " ", "2007", "x", "Microsoft Word - Document1", "print"] { assert_eq!(titled(title), "", "{title}"); }
    for (told, title) in [(" Война \n и мир ", "Война и мир"), ("Documentation of 7.4", "Documentation of 7.4"), ("Node.js", "Node.js"), ("Printing", "Printing"), ("Title and Deed", "Title and Deed")] { assert_eq!(titled(told), title); }
}

/// A file of pages with these contents, 400 by 600 points, in Helvetica; `more`: what a page has beside them.
fn made(pages: &[String], more: &str) -> Document {
    let kids: String = (0..pages.len()).map(|nth| format!("{} 0 R ", 2 * nth + 4)).collect();
    let mut out = format!("%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Count {} /Kids [{kids}] /MediaBox [0 0 400 600] /Resources << /Font << /F1 3 0 R >> >> >> endobj\n3 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> endobj\n", pages.len());
    for (nth, page) in pages.iter().enumerate() { out += &format!("{0} 0 obj << /Type /Page /Parent 2 0 R /Contents {1} 0 R {more} >> endobj\n{1} 0 obj << /Length {2} >> stream\n{page}\nendstream endobj\n", 2 * nth + 4, 2 * nth + 5, page.len()); }
    Document::open((out + "trailer << /Root 1 0 R >>\n").into_bytes(), b"").unwrap()
}
fn line(size: f32, x: f32, y: f32, text: &str) -> String { format!("BT /F1 {size} Tf {x} {y} Td ({text}) Tj ET\n") }

/// Words are found on every page, on and back and round the end, and each hit is shown and marked where it stands.
#[test]
fn words_are_found_on_the_pages() {
    for (zoom, turn, screen) in [(Zoom::Auto, 0, (1280, 772)), (Zoom::Percent(400), 0, (700, 500)), (Zoom::Whole, 0, (1280, 772)), (Zoom::Width, 1, (900, 600)), (Zoom::Percent(300), 3, (320, 500))] {
        let mut book = sheets(zoom);
        book.set(zoom, turn);
        book.resize(screen);
        let texts = book.texts.clone();
        let mut at = { let (page, below) = book.below(); texts.place(page, &below) };
        assert_eq!(at, Place::default());
        let mut found = vec![];
        loop {
            let Some((hit, round)) = find::find(&Whole(&texts), "НИ ОДНА строка", at, false) else { panic!("not found") };
            if round { break; }
            let areas = texts.boxes(hit.place.chapter, hit.block, hit.from, hit.to);
            book.show(hit.place.chapter, &areas);
            assert!(book.sees(hit.place.chapter, &areas), "{zoom:?} {turn} {hit:?} {areas:?}");
            // What was shown is not moved again, and it is below what the screen begins with.
            let top = book.place();
            book.show(hit.place.chapter, &areas);
            assert_eq!(book.place(), top);
            found.push(hit.place);
            at = Place { at: hit.place.at + 1, ..hit.place };
        }
        // Once in every Russian paragraph.
        assert_eq!((found.len(), found.windows(2).all(|two| two[0] < two[1])), (29, true), "{zoom:?}");
        let (last, round) = find::find(&Whole(&texts), "ни одна строка", Place::default(), true).unwrap();
        assert_eq!((last.place, round), (found[28], true));
    }
    // As long as it is wanted.
    let book = sheets(Zoom::Auto);
    let mut asked = vec![];
    assert_eq!(find::find_while(&Whole(&book.texts), "no such words", Place { chapter: 6, at: 0 }, false, &mut |page| { asked.push(page); asked.len() < 5 }), Err(2));
    assert_eq!(asked, [6, 7, 0, 1, 2]);
    assert!(!book.texts.is_none());
    // Pages of pictures alone.
    let empty = Sheets::new(blank(&[(300, 300), (300, 300)]), Zoom::Auto, 0);
    assert_eq!(find::find(&Whole(&empty.texts), "words", Place::default(), false), None);
    assert!(empty.texts.is_none() && !empty.texts.has(1) && empty.texts.words(Place::default(), 9).is_empty());
}

/// The dots behind what was found change as the paper does; those elsewhere stay.
#[test]
fn what_was_found_is_marked_on_the_page() {
    for paper in 0..PAPERS.len() {
        let mut book = sheets(Zoom::Auto);
        book.resize((1280, low(1280, 800, 20).y));
        let (hit, _) = find::find(&Whole(&book.texts), "steps: set a font", Place::default(), false).unwrap();
        let areas = book.texts.boxes(hit.place.chapter, hit.block, hit.from, hit.to);
        assert_eq!(areas.len(), 1);
        book.show(hit.place.chapter, &areas);
        let (plain, _) = painted(&mut book, (1280, 800), paper, &[], "");
        book.hit = Some((hit.place.chapter, areas));
        let (dots, _) = painted(&mut book, (1280, 800), paper, &[], "");
        picture(["found-cream", "found", "found-night"][paper], &dots, 1280);
        let changed: Vec<usize> = (0..dots.len()).filter(|&at| dots[at] != plain[at]).collect();
        let (left, right) = (changed.iter().map(|at| at % 1280).min().unwrap(), changed.iter().map(|at| at % 1280).max().unwrap());
        let (top, bottom) = (changed[0] / 1280, changed[changed.len() - 1] / 1280);
        // 16 letters of 11 points at 1.75 dots a point, and most of the box is paper.
        assert!((110..200).contains(&(right - left)) && (12..24).contains(&(bottom - top)) && (200..300).contains(&top), "{left}..{right} {top}..{bottom}");
        assert!(changed.iter().filter(|&&at| dots[at] == PAPERS[paper].found).count() * 2 > changed.len());
    }
}

#[test]
fn a_text_is_set_anew() {
    let book = sheets(Zoom::Auto);
    let anew = Reflowed::new(book.texts.clone(), &book.contents);
    let all: Vec<_> = (0..anew.chapters()).map(|nth| anew.chapter(nth)).collect();
    for (blocks, length) in &all {
        let mut at = 0;
        for block in blocks { let long = block.text.chars().count(); assert_eq!(block.at, at); at += long + 1; assert!(block.spans.iter().all(|span| span.from < span.to && span.to <= long)); }
        assert_eq!(*length, at.saturating_sub(1));
    }
    assert_eq!((all[0].0[0].look, all[2].0[0].look, all[2].0[1].look), (Look::Title, Look::Title, Look::Text));
    assert!(all[2].0[0].spans.iter().any(|span| span.tone == Tone::Strong));
    // The last paragraph of a page goes on with the next one's first.
    assert!(all[4].0.iter().any(|block| block.text.starts_with("Letter") && block.fixed));
    // Links and contents lead to the headings.
    let link = |text: &str| all.iter().flat_map(|all| &all.0).find(|block| block.text == text).unwrap().spans.iter().find_map(|span| if let Tone::Link(link) = span.tone { Some((link, span.to - span.from)) } else { None }).unwrap();
    let (to, long) = link("3. Таблица размеров");
    assert_eq!((anew.follow(to), long), (Leads::Place(Place { chapter: 4, at: 0 }), 19));
    assert_eq!(anew.follow(link("The rules of the format are in ISO 32000-1.").0), Leads::Outside("https://www.iso.org/standard/51502.html".into()));
    assert_eq!((anew.follow(usize::MAX), anew.follow(9)), (Leads::Nowhere, Leads::Nowhere));
    assert_eq!(anew.contents().iter().map(|entry| entry.title.as_str()).collect::<Vec<_>>()[3], "The page on its side");
    assert_eq!((0..6).map(|nth| anew.entry(nth)).collect::<Vec<_>>(), [2, 3, 4, 6, 7].iter().map(|&chapter| Some(Place { chapter, at: 0 })).chain([None]).collect::<Vec<_>>());
    // Paged as any book is, from the first page to the last.
    let mut pager = Pager::new();
    pager.set(&anew, pages::Setting { width: 40, rows: 10, columns: 1, size: 0 });
    let mut count = 1;
    while pager.next(&anew) { count += 1; }
    assert!((30..45).contains(&count) && pager.place().chapter == 7, "{count} {:?}", pager.place());
}

/// What all pages have at their edges is left out, and paragraphs go on over the ends of columns and pages.
#[test]
fn pages_of_a_book_are_joined() {
    let full = "a line of the text that goes on as far as there is room";
    let note = |nth: usize| format!("Note {} is smaller than the text.", "x".repeat(nth + 1));
    // Page `nth` ends in the middle of a sentence, and has a note at its foot.
    let page = |nth: usize| {
        let mut out = line(9.0, 60.0, 560.0, if nth % 2 == 0 { "The Name of the Book" } else { "The Name of a Chapter" }) + &line(9.0, 190.0, 30.0, &format!("- {} -", nth + 1));
        out += &line(12.0, 40.0, 500.0, &format!("ends the sentence {nth}."));
        for one in 0..3 { out += &line(12.0, if one == 0 { 55.0 } else { 40.0 }, 480.0 - 14.0 * one as f32, &if one == 0 { format!("Paragraph {nth}: {}", &full[..41]) } else { full.to_string() }); }
        out + &line(8.0, 40.0, 60.0, &note(nth))
    };
    let book = Sheets::new(made(&(0..40).map(page).collect::<Vec<_>>(), ""), Zoom::Auto, 0);
    let anew = Reflowed::new(book.texts.clone(), &book.contents);
    let all: Vec<_> = (0..40).map(|nth| anew.chapter(nth).0).collect();
    let of = |nth: usize| all[nth].iter().map(|block| block.text.as_str()).collect::<Vec<_>>();
    let whole = |nth: usize| format!("Paragraph {nth}: {} {full} {full} ends the sentence {}.", &full[..41], nth + 1);
    assert_eq!(of(0), ["The Name of the Book", "ends the sentence 0.", &whole(0), &note(0)]);
    for nth in 1..39 { assert_eq!(of(nth), [whole(nth), note(nth)], "{nth}"); }
    // All of it is found on the pages.
    assert!(find::find(&Whole(&book.texts), "- 12 -", Place::default(), false).is_some());
    // Every character is on the page it came from, and the way back leads to it.
    for nth in [0, 5, 16, 38] {
        let (blocks, _) = anew.chapter(nth);
        for block in &blocks {
            for at in 0..block.text.chars().count() {
                let place = Place { chapter: nth, at: block.at + at };
                let (page, area) = book.texts.stands(place);
                assert_eq!(page, nth + (block.text.starts_with("Paragraph") && at >= whole(nth).find(" ends").unwrap() + 1) as usize, "{nth} {at}");
                if let Some(area) = area { let back = book.texts.anew(page, &|one| one == area); assert!(back.chapter == nth && back.at <= place.at && place.at - back.at < 2, "{place:?} {back:?}"); }
            }
        }
    }
    // What has more than the page's number in it is a text of its own, and a page with nothing but a number keeps it.
    let page = |nth: usize| if nth == 2 { line(9.0, 190.0, 30.0, "3") } else { line(9.0, 60.0, 560.0, &format!("Page {} of 4", nth + 1)) + &line(9.0, 60.0, 40.0, &format!("Page {} lists {} to {}.", nth + 1, 10 * nth, 10 * nth + 9)) + &line(12.0, 40.0, 300.0, "Words.") };
    let four = Sheets::new(made(&(0..4).map(page).collect::<Vec<_>>(), ""), Zoom::Auto, 0);
    let anew = Reflowed::new(four.texts.clone(), &four.contents);
    assert_eq!((0..4).map(|nth| anew.chapter(nth).0.into_iter().map(|block| block.text).collect::<Vec<_>>()).collect::<Vec<_>>(),
        [vec!["Page 1 of 4", "Words.", "Page 1 lists 0 to 9."], vec!["Words.", "Page 2 lists 10 to 19."], vec!["3"], vec!["Words.", "Page 4 lists 30 to 39."]]);
    // Numbers of pages are written in letters too.
    let page = |nth: usize| line(9.0, 190.0, 30.0, ["ii", "iii", "iv"][nth]) + &line(12.0, 40.0, 300.0, ["Words.", "civic.", "x"][nth]);
    let three = Sheets::new(made(&(0..3).map(page).collect::<Vec<_>>(), ""), Zoom::Auto, 0);
    let anew = Reflowed::new(three.texts.clone(), &three.contents);
    assert_eq!((0..3).map(|nth| anew.chapter(nth).0.into_iter().map(|block| block.text).collect::<Vec<_>>()).collect::<Vec<_>>(), [vec!["Words."], vec!["civic."], vec!["x"]]);
    // What a file says is none of its text goes from the edges, and from elsewhere if the pages beside have it too.
    let aside = |x: f32, y: f32, text: &str| format!("/Artifact BMC {} EMC\n", line(9.0, x, y, text));
    let page = |nth: usize| aside(60.0, 560.0, &format!("A head of {}", ["one", "two", "three"][nth])) + &aside(60.0, 300.0, "Draft") + &aside(60.0, 250.0, &format!("Name {}:", ["one", "two", "three"][nth])) + &line(12.0, 40.0, 200.0, "Words.");
    let three = Sheets::new(made(&(0..3).map(page).collect::<Vec<_>>(), ""), Zoom::Auto, 0);
    let anew = Reflowed::new(three.texts.clone(), &three.contents);
    assert_eq!((0..3).map(|nth| anew.chapter(nth).0.into_iter().map(|block| block.text).collect::<Vec<_>>()).collect::<Vec<_>>(), [vec!["Draft", "Name one:", "Words."], vec!["Name two:", "Words."], vec!["Name three:", "Words."]]);
    // One paragraph over all pages is in parts, none of it lost and none twice.
    let long = Sheets::new(made(&(0..40).map(|nth| (0..3).map(|one| line(12.0, 40.0, 400.0 - 14.0 * one as f32, &format!("word{} {full}", 3 * nth + one))).collect::<String>()).collect::<Vec<_>>(), ""), Zoom::Auto, 0);
    let anew = Reflowed::new(long.texts.clone(), &long.contents);
    let blocks: Vec<_> = (0..40).flat_map(|nth| anew.chapter(nth).0).collect();
    let words: Vec<String> = blocks.iter().flat_map(|block| block.text.split(' ').filter(|word| word.starts_with("word")).map(String::from).collect::<Vec<_>>()).collect();
    assert_eq!((blocks.len(), words), (3, (0..120).map(|nth| format!("word{nth}")).collect::<Vec<_>>()));
}

/// From the pages to the text and back the reader stays where they were.
#[test]
fn places_go_from_pages_to_the_text_and_back() {
    let mut book = sheets(Zoom::Auto);
    book.resize((1280, 772));
    let texts = book.texts.clone();
    let anew = Reflowed::new(texts.clone(), &book.contents);
    let squeezed = |text: String| text.replace('\u{AD}', "").split_whitespace().collect::<Vec<_>>().join(" ");
    let words = |place: Place| { let mut at = place.at; for block in anew.chapter(place.chapter).0 { let long = block.text.chars().count(); if at < long { return block.text.chars().skip(at).take(12).collect::<String>(); } at -= long + 1; } String::new() };
    let mut seen = vec![];
    for step in 0..200 {
        let was = book.place();
        let (to, on) = { let (page, below) = book.below(); (texts.anew(page, &below), texts.place(page, &below)) };
        // The same words are first on the screen and in the text.
        let (own, whole) = (squeezed(words(to)), texts.words(on, 12));
        assert!(!own.is_empty() && whole.starts_with(&own), "{step} {was:?} {to:?}: {own}, {whole}");
        let (page, area) = texts.stands(to);
        let back = book.place_of(page, area);
        // Within a line or two of the top, or at the next page's beginning when only its margin is seen.
        assert!(back.chapter == was.chapter && back.at.abs_diff(was.at) < 1100 || back.at == 0 && back.chapter - was.chapter < 2, "{was:?} {back:?}");
        seen.push(to);
        if !book.scroll(97) { break; }
    }
    assert!(seen.windows(2).all(|two| two[0] <= two[1]) && seen.len() > 100);
    // A mark below a part of a page, and one of a page that is no more.
    let place = texts.anew(3, &|area| book.is_below(Place { chapter: 3, at: 5000 }, area));
    assert!(place.chapter == 3 && place.at > 300, "{place:?}");
    assert!(book.is_below(Place { chapter: 99, at: 0 }, [0.0; 4]));
    assert_eq!(texts.anew(99, &|_| true).chapter, 99);
    assert_eq!(texts.stands(Place { chapter: 99, at: 7 }), (99, None));
}

#[test]
fn papers_keep_the_letters_and_the_colours() {
    let [cream, white, night] = &PAPERS;
    assert_eq!((tinted(0xFF12_3456, white), tinted(0xFFFF_FFFF, cream), tinted(0xFF00_0000, cream)), (0x12_3456, cream.paper, 0));
    assert_eq!((tinted(0xFFFF_FFFF, night), tinted(0xFF00_0000, night)), (night.paper, night.ink), "{:x} {:x}", tinted(0xFFFF_FFFF, night), tinted(0xFF00_0000, night));
    // On a dark paper a dark blue becomes a light one, and red stays red.
    let [r, g, b] = [16, 8, 0].map(|n| tinted(0xFF00_0080, night) >> n & 255);
    assert!(b > r + 0x40 && r.abs_diff(g) < 16 && b > 0x90, "{r:x} {g:x} {b:x}");
    let [r, g, b] = [16, 8, 0].map(|n| tinted(0xFFFF_0000, night) >> n & 255);
    assert!(r > 0xA0 && g < 0x40 && b < 0x40, "{r:x} {g:x} {b:x}");
    for dot in (0..0x100_0000).step_by(977) { for paper in &PAPERS { assert!(tinted(dot, paper) >> 24 == 0); } }
}

/// The screens QEMU's check compares with: the sums of their dots. To write them again after a change: MIND_WRITE=1;
/// MIND_PICTURES=<directory> writes the screens themselves.
#[test]
fn screens_are_painted_as_they_were() {
    let mut sums = String::new();
    let mark = Place { chapter: 1, at: 0 };
    let mut one = |name: &str, screen: (usize, usize), zoom: Zoom, turn: u8, paper: usize, place: Place, marks: &[Place]| {
        let mut book = sheets(zoom);
        book.set(zoom, turn);
        book.resize((screen.0, low(screen.0, screen.1, 20).y));
        book.go(place);
        let (dots, _) = painted(&mut book, screen, paper, marks, "");
        picture(name, &dots, screen.0);
        let rgb: Vec<u8> = dots.iter().flat_map(|dot| [(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8]).collect();
        sums += &format!("{name} {} {} {}\n", screen.0, screen.1, sha256::digest(&rgb).iter().map(|byte| format!("{byte:02x}")).collect::<String>());
    };
    let at = |chapter: usize| Place { chapter, at: 0 };
    let screen = (1280, 800);
    one("cover", screen, Zoom::Auto, 0, 1, at(0), &[]);
    one("contents", screen, Zoom::Auto, 0, 1, at(1), &[]);
    one("marked", screen, Zoom::Auto, 0, 1, at(1), &[mark]);
    one("chapter", screen, Zoom::Auto, 0, 1, at(3), &[]);
    one("table", screen, Zoom::Auto, 0, 1, at(4), &[]);
    one("night", screen, Zoom::Auto, 0, 2, at(4), &[]);
    one("whole", screen, Zoom::Whole, 0, 2, at(5), &[]);
    one("turned", screen, Zoom::Whole, 1, 2, at(5), &[]);
    one("large", screen, Zoom::Percent(300), 0, 0, at(3), &[]);
    one("phone", (360, 760), Zoom::Auto, 0, 1, at(3), &[]);
    // What was found, on its page; and the text set anew from that page on, with a mark there, as in the check.
    let mut book = sheets(Zoom::Auto);
    book.resize((1280, low(1280, 800, 20).y));
    let search = |book: &mut Sheets, words: &str, from: Place| {
        let hit = find::find(&Whole(&book.texts), words, from, false).unwrap().0;
        let areas = book.texts.boxes(hit.place.chapter, hit.block, hit.from, hit.to);
        book.show(hit.place.chapter, &areas);
        book.hit = Some((hit.place.chapter, areas));
        Place { at: hit.place.at + 1, ..hit.place }
    };
    let next = search(&mut book, "размер страницы", Place::default());
    let mut keep = |name: &str, dots: Vec<u32>| {
        picture(name, &dots, 1280);
        let rgb: Vec<u8> = dots.iter().flat_map(|dot| [(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8]).collect();
        sums += &format!("{name} 1280 800 {}\n", sha256::digest(&rgb).iter().map(|byte| format!("{byte:02x}")).collect::<String>());
    };
    keep("found", painted(&mut book, screen, 1, &[], "").0);
    search(&mut book, "размер страницы", next);
    keep("again", painted(&mut book, screen, 1, &[], "").0);
    let anew = Reflowed::new(book.texts.clone(), &book.contents);
    let mut pager = Pager::new();
    let plan = page::plan(1280, 800, 20, false);
    pager.set(&anew, plan.setting);
    let title = titled(&book.book.told("Title"));
    let mut text = |name: &str, pager: &mut Pager, hit: Option<find::Hit>| {
        let mut dots = vec![0; 1280 * 800];
        page::paint(&mut Dots { dots: &mut dots, width: 1280, height: 800 }, page::Reading { book: &anew, title: &title, marks: &mut [Place { chapter: 2, at: 0 }].into_iter(), hit }, pager, &plan, &PAPERS[0], "");
        keep(name, dots);
    };
    pager.go(&anew, { let (page, below) = book.below(); book.texts.anew(page, &below) });
    text("anew", &mut pager, None);
    pager.go(&anew, Place { chapter: 4, at: 0 });
    let hit = find::find(&anew, "letter 216", pager.place(), false).unwrap().0;
    pager.show(&anew, hit.place);
    text("rows", &mut pager, Some(hit));
    let path = "tests/data/read/sheets.txt";
    if std::env::var_os("MIND_WRITE").is_some() { std::fs::write(path, &sums).unwrap(); }
    assert_eq!(std::fs::read_to_string(path).unwrap(), sums);
}
