//! Host tests of the text of a PDF file's pages (266-APP-0332): letters into words, lines, columns and paragraphs.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/pdf_text_host.rs -o <out> && <out>
extern crate alloc;
extern crate self as mind;

#[allow(dead_code)]
#[path = "../libmind/src/charset.rs"]
mod charset;
#[allow(dead_code)]
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[allow(dead_code)]
#[path = "../libmind/src/md5.rs"]
mod md5;
#[allow(dead_code)]
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[allow(dead_code)]
#[path = "../libmind/src/opentype.rs"]
mod opentype;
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
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[allow(dead_code)]
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[allow(dead_code)]
#[path = "../libmind/src/voice"]
mod voice { pub mod math; }
#[allow(dead_code)]
#[path = "../libmind/src/letters.rs"]
mod letters;
#[allow(dead_code)]
#[path = "../read/src/pdf/mod.rs"]
mod pdf;

use pdf::draw::{letters as gathered, Letter, Store};
use pdf::pages::Document;
use pdf::text::{paragraphs, Para};

fn told(book: &Document, nth: usize) -> Vec<Para> { paragraphs(&gathered(&book.file, &book.pages[nth], &mut Store::default(), &|| true)) }

/// A file of pages with these contents, 400 by 600 points, in Helvetica (F1), bold (F2) and Courier (F3), none of them in it.
fn made(pages: &[&str]) -> Document {
    let kids: String = (0..pages.len()).map(|nth| format!("{} 0 R ", 2 * nth + 6)).collect();
    let mut out = format!("%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Count {} /Kids [{kids}] /MediaBox [0 0 400 600] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> >> endobj\n", pages.len());
    for (nth, name) in ["Helvetica", "Helvetica-Bold", "Courier"].iter().enumerate() { out += &format!("{} 0 obj << /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >> endobj\n", nth + 3); }
    for (nth, page) in pages.iter().enumerate() { out += &format!("{0} 0 obj << /Type /Page /Parent 2 0 R /Contents {1} 0 R >> endobj\n{1} 0 obj << /Length {2} >> stream\n{page}\nendstream endobj\n", 2 * nth + 6, 2 * nth + 7, page.len()); }
    Document::open((out + "trailer << /Root 1 0 R >>\n").into_bytes(), b"").ok().unwrap()
}
fn texts(content: &str) -> Vec<String> { told(&made(&[content]), 0).into_iter().map(|para| para.text).collect() }
/// Lines one below another.
fn lines(font: &str, size: f32, (x, y): (f32, f32), step: f32, all: &[&str]) -> String { all.iter().enumerate().map(|(nth, line)| format!("BT /{font} {size} Tf {x} {} Td ({line}) Tj ET\n", y - step * nth as f32)).collect() }

const RUSSIAN: &str = "Программа показывает страницы так, как они заданы в файле: буквы стоят там же, где на бумаге, и ни одна строка не переносится иначе. Поэтому размер страницы выбирает читатель, а не программа.";
const ENGLISH: &str = "A page is a list of steps: set a font, move to a place, show some letters, fill a shape. The reader goes through them in their order and paints each over what is there already. Nothing in the file is run as a program.";

/// Every paragraph of the document scripts/pdf_sheets.py has made is read as it was written.
#[test]
fn a_document_is_read_as_it_was_written() {
    let book = Document::open(std::fs::read("tests/data/read/pdf/sheets.pdf").unwrap(), b"").ok().unwrap();
    let pages: Vec<Vec<Para>> = (0..book.pages.len()).map(|nth| told(&book, nth)).collect();
    let of = |nth: usize| pages[nth].iter().map(|para| para.text.as_str()).collect::<Vec<_>>();
    assert_eq!(of(0), ["Листы", "A document to turn the pages of", "MIND Core, 2026"]);
    assert_eq!(of(1), ["Содержание", "1. Как устроена страница", "2. What a page is made of", "3. Таблица размеров", "4. The page on its side", "5. Последняя глава", "The rules of the format are in ISO 32000-1."]);
    assert_eq!((of(2)[0], of(2).len(), pages[2][0].size > 1.5 * pages[2][1].size), ("Как устроена страница", 6, true));
    for (nth, para) in of(2)[1..].iter().enumerate() {
        let (first, second) = (if nth % 2 == 0 { RUSSIAN } else { ENGLISH }, if nth % 3 == 1 { ENGLISH } else { RUSSIAN });
        assert_eq!(*para, format!("1.{}. {first} {second}", nth + 1));
    }
    let rows: Vec<&Para> = pages[4].iter().filter(|para| para.fixed).collect();
    assert_eq!(rows.iter().map(|para| (para.text.as_str(), para.gap)).collect::<Vec<_>>(), [("Лист    мм         points", true), ("A4      210 × 297  595 × 842", false), ("A5      148 × 210  420 × 595", false), ("Letter  216 × 279  612 × 792", false), ("Legal   216 × 356  612 × 1008", false)]);
    // The page that lies on its side reads as the others do; all characters have a box on their page.
    assert_eq!((of(6)[0], of(6).len()), ("The page on its side", 3));
    for (nth, paras) in pages.iter().enumerate() {
        let (w, h) = book.pages[nth].size();
        for para in paras { assert_eq!(para.boxes.len(), para.text.chars().count()); assert!(para.boxes.iter().all(|b| b[0] >= 0.0 && b[1] >= 0.0 && b[2] <= w as f32 && b[3] <= h as f32 && b[0] <= b[2] && b[1] < b[3]), "{}", para.text); }
    }
}

#[test]
fn letters_make_words_and_lines_paragraphs() {
    // Words are told by gaps, whatever is drawn at once; what was drawn twice is read once.
    assert_eq!(texts("BT /F1 10 Tf 50 500 Td [(W) 80 (o) -20 (rds) -400 (a) (p) (art)] TJ ET"), ["Words apart"]);
    assert_eq!(texts("BT /F1 10 Tf 3 Tc 50 500 Td (Wide words) Tj ET"), ["Wide words"]);
    assert_eq!(texts("BT /F2 10 Tf 50 500 Td (Bold) Tj 0.2 0 Td (Bold) Tj ET"), ["Bold"]);
    // Lines that are full go on, a short one ends; one set in begins; a word parted at the end is whole again.
    let story = lines("F1", 10.0, (50.0, 500.0), 12.0, &["The first paragraph has lines that go on as far as the oth-", "ers do and ends here.", "   And this one is set in, which begins another, and it is as", "long as a line may be, so that it goes on in the next one too"]);
    let paras = told(&made(&[&story]), 0);
    assert_eq!(paras.iter().map(|para| para.text.as_str()).collect::<Vec<_>>(), ["The first paragraph has lines that go on as far as the oth\u{AD}ers do and ends here.", "And this one is set in, which begins another, and it is as long as a line may be, so that it goes on in the next one too"]);
    assert_eq!((paras[0].indent, paras[1].indent, paras[0].gap), (false, true, true));
    // Small letters above the line are of the word they stand by; ligatures are letters.
    assert_eq!(texts("BT /F1 10 Tf 50 500 Td (word) Tj /F1 6 Tf 4 Ts (2) Tj 0 Ts /F1 10 Tf ( and more) Tj ET"), ["word2 and more"]);
    // Lists have a paragraph an item.
    assert_eq!(texts(&lines("F1", 10.0, (50.0, 500.0), 12.0, &["1. The first thing of a list that is as long as others are", "2. The second thing of it, which is as long as others are", "3. The third"])).len(), 3);
}

#[test]
fn columns_are_read_one_after_another() {
    let left = ["This is the column that stands", "at the left, and its lines are as", "long as there is room for them,", "all four."];
    let right = ["The one at the right is read", "after it, though its lines stand", "on the same level and might be", "taken for the same."];
    let both = [left.join(" "), right.join(" ")];
    let head = "BT /F2 16 Tf 50 550 Td (A title over both of the columns here) Tj ET\n";
    let page = |between: f32| { let mut all = String::from(head); for nth in 0..4 { let y = 500.0 - 12.0 * nth as f32; all += &lines("F1", 10.0, (50.0, y), 0.0, &[left[nth]]); all += &lines("F1", 10.0, (50.0 + between, y), 0.0, &[right[nth]]); } all };
    // Far from one another, and as near as words are.
    for between in [200.0, 165.0, 160.0] { assert_eq!(texts(&page(between)), ["A title over both of the columns here", &both[0], &both[1]], "{between}"); }
    // Short cells side by side are rows of a table instead.
    let table = ["Name", "Size", "Date"].iter().enumerate().map(|(x, name)| lines("F1", 10.0, (50.0 + 90.0 * x as f32, 500.0), 14.0, &[name, "one", "two two", "three"])).collect::<String>();
    let rows = told(&made(&[&table]), 0);
    assert_eq!(rows.iter().map(|row| (row.fixed, row.text.split_whitespace().collect::<Vec<_>>().join(" "))).collect::<Vec<_>>(), [(true, "Name Size Date".into()), (true, "one one one".into()), (true, "two two two two two two".into()), (true, "three three three".into())]);
    // Numbers that end one under another do so still, and a row that lacks a cell leaves its place empty.
    let table = lines("F1", 10.0, (50.0, 500.0), 14.0, &["Apples", "Pears"]) + &lines("F1", 10.0, (150.0, 500.0), 14.0, &["1234", "2345"]) + &lines("F1", 10.0, (250.0, 500.0), 14.0, &["9"]) + "BT /F1 10 Tf 50 472 Td (Plums) Tj ET BT /F1 10 Tf 161.12 472 Td (17) Tj ET BT /F1 10 Tf 250 472 Td (5) Tj ET";
    assert_eq!(texts(&table), ["Apples  1234  9", "Pears   2345", "Plums     17  5"]);
    // A program keeps its spaces.
    assert_eq!(texts(&lines("F3", 10.0, (50.0, 500.0), 12.0, &["fn main\\(\\) {", "    let a  = 1;", "}"])), ["fn main() {", "    let a  = 1;", "}"]);
}

#[test]
fn what_a_file_says_of_its_text_is_believed() {
    // Letters with a text of their own, what is no part of the text, letters that are not seen, and those outside a clip.
    assert_eq!(texts("BT /F1 10 Tf 50 500 Td /Span << /ActualText (whole) >> BDC (wh) Tj 20 0 Td (le) Tj EMC ET"), ["whole"]);
    let paras = told(&made(&["BT /F1 10 Tf 50 580 Td /Artifact BMC (Header) Tj EMC 0 -80 Td (Text) Tj ET"]), 0);
    assert_eq!(paras.iter().map(|para| (para.text.as_str(), para.aside)).collect::<Vec<_>>(), [("Header", true), ("Text", false)]);
    assert_eq!(texts("BT 3 Tr /F1 10 Tf 50 500 Td (A scanned page) Tj ET"), ["A scanned page"]);
    assert_eq!(texts("q 0 0 100 600 re W n BT /F1 10 Tf 50 500 Td (seen) Tj 200 0 Td (cut) Tj ET Q"), ["seen"]);
    // Text upwards and upside down.
    let paras = told(&made(&["BT /F1 10 Tf 50 500 Td (Level text comes first) Tj ET BT /F1 10 Tf 0 1 -1 0 300 200 Tm (goes up) Tj ET BT /F1 10 Tf -1 0 0 -1 200 100 Tm (on its head) Tj ET"]), 0);
    assert_eq!(paras.iter().map(|para| para.text.as_str()).collect::<Vec<_>>(), ["Level text comes first", "on its head", "goes up"]);
    let up = &paras[2].boxes;
    assert!(up[0][1] > up[6][1] && (up[0][0] - up[6][0]).abs() < 1.0 && up[0][3] <= 400.5 && up[0][3] > 390.0, "{up:?}");
}

/// Letters at any place in any order: nothing is lost, every character has a box, and it is done in a moment.
#[test]
fn any_letters_are_taken() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |most: u32| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; ((seed >> 20) % most as u64) as u32 };
    let signs = ['a', 'B', '1', '.', '-', ' ', 'ﬁ', '´', 'é', 'ж', 'ש', 'م', '中', '\u{FFFD}', '•', '('];
    for round in 0..3000 {
        let (count, spread, ways) = (next(120), [30, 300, 3000][next(3) as usize], next(3));
        let mut all = Vec::new();
        for _ in 0..count {
            let size = [0.0, 0.01, 6.0, 10.0, 10.0, 10.0, 300.0][next(7) as usize];
            let (x, y, wide) = (next(spread) as f32 - 5.0, (next(spread) / 12 * 12) as f32, size * next(12) as f32 / 10.0);
            let (along, up) = match if ways == 0 { 0 } else { next(5) } { 1 => ((0.0, -wide), (-size, 0.0)), 2 => ((-wide, 0.0), (0.0, size)), 3 => ((wide * 0.6, wide * 0.8), (size * 0.8, -size * 0.6)), 4 if ways == 2 => ((f32::NAN, 1.0), (f32::INFINITY, 1.0)), _ => ((wide, 0.0), (0.0, -size)) };
            all.push(Letter { c: signs[next(signs.len() as u32) as usize], at: (x, y), along, up, looks: next(16) as u8 });
        }
        for para in paragraphs(&all) {
            assert_eq!(para.boxes.len(), para.text.chars().count(), "{round}");
            assert!(!para.text.trim().is_empty() && para.boxes.iter().flatten().all(|n| n.is_finite()), "{round}: {para:?}");
            assert!(para.looks.iter().all(|&(from, to, _)| from < to && to <= para.boxes.len()));
        }
    }
    // As many letters as are ever gathered, on one line, on one place, and all over the page: some ten seconds on a machine with
    // nothing else to do, and hours if each letter were compared with each.
    for way in 0..4 {
        let all: Vec<Letter> = (0..1 << 18).map(|nth| { let (x, y) = match way { 0 => (nth as f32 * 40.0, 100.0), 1 => (100.0, 100.0), 2 => (next(600) as f32, next(800) as f32), _ => ((nth % 512) as f32 * 30.0, (nth / 512) as f32 * 12.0) }; Letter { c: if nth % 3 == 0 { '1' } else { 'ש' }, at: (x, y), along: (6.0, 0.0), up: (0.0, -10.0), looks: 0 } }).collect();
        let started = std::time::Instant::now();
        let paras = paragraphs(&all);
        let took = started.elapsed();
        println!("{way}: {} paragraphs in {took:?}", paras.len());
        assert!(took.as_secs() < 120, "{way}: {took:?}");
    }
}

/// MIND_FILE=<file> MIND_FIRST=<page>: its paragraphs and where they are (development aid, not run by itself).
#[test]
#[ignore]
fn what_a_page_reads() {
    let book = Document::open(std::fs::read(std::env::var("MIND_FILE").unwrap()).unwrap(), b"").ok().unwrap();
    for para in told(&book, std::env::var("MIND_FIRST").map_or(0, |n| n.parse::<usize>().unwrap() - 1)) {
        let around = para.boxes.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[2]), b[3].max(p[3])]);
        println!("{:?} size {:.1}{}{}{}{} {:?}\n    {}", around.map(|n| n.round() as i32), para.size, if para.gap { " gap" } else { "" }, if para.indent { " indent" } else { "" }, if para.fixed { " fixed" } else { "" }, if para.aside { " aside" } else { "" }, para.looks.len(), para.text);
    }
}

/// MIND_FILE=<file>: how long its pages' letters and paragraphs take (development aid, not run by itself).
#[test]
#[ignore]
fn how_long_it_takes() {
    let book = Document::open(std::fs::read(std::env::var("MIND_FILE").unwrap()).unwrap(), b"").ok().unwrap();
    let mut store = Store::default();
    let (mut first, mut second, mut count, pages) = (0.0, 0.0, 0, book.pages.len().min(300));
    for nth in 0..pages {
        let started = std::time::Instant::now();
        let letters = gathered(&book.file, &book.pages[nth], &mut store, &|| true);
        first += started.elapsed().as_secs_f64();
        let started = std::time::Instant::now();
        let _ = paragraphs(&letters);
        second += started.elapsed().as_secs_f64();
        count += letters.len();
    }
    println!("{pages} pages, {count} letters: gathered in {:.2} ms a page, set in {:.2} ms a page", first * 1000.0 / pages as f64, second * 1000.0 / pages as f64);
}

/// MIND_CORPUS=<directory> MIND_OUT=<directory>: the texts of all files' first pages (development aid, not run by itself).
#[test]
#[ignore]
fn what_a_corpus_reads() {
    let root = std::path::PathBuf::from(std::env::var("MIND_CORPUS").unwrap());
    let out = std::path::PathBuf::from(std::env::var("MIND_OUT").unwrap());
    let most: usize = std::env::var("MIND_PAGES").ok().and_then(|n| n.parse().ok()).unwrap_or(20);
    let mut files = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(path) = stack.pop() { if path.is_dir() { for entry in std::fs::read_dir(path).unwrap() { stack.push(entry.unwrap().path()); } } else if path.extension().is_some_and(|e| e == "pdf") { files.push(path); } }
    files.sort();
    for path in files {
        let name = path.strip_prefix(&root).unwrap().display().to_string().replace('/', "_");
        let Ok(book) = Document::open(std::fs::read(&path).unwrap(), b"") else { continue };
        let mut store = Store::default();
        for (nth, page) in book.pages.iter().enumerate().take(most) {
            let begun = std::time::Instant::now();
            let letters = gathered(&book.file, page, &mut store, &|| true);
            let first = begun.elapsed();
            let all = paragraphs(&letters);
            println!("{name} {} letters={} paras={} us={}+{}", nth + 1, letters.len(), all.len(), first.as_micros(), (begun.elapsed() - first).as_micros());
            for para in &all { assert_eq!(para.boxes.len(), para.text.chars().count(), "{name} {}", nth + 1); }
            std::fs::write(out.join(format!("{name}-{}.txt", nth + 1)), all.iter().map(|para| format!("{}\n", para.text.replace('\u{AD}', ""))).collect::<String>()).unwrap();
        }
    }
}
