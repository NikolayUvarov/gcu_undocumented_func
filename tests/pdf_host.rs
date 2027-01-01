//! Host tests of `read`'s PDF files (266-APP-0328): values, tables old and new, damaged files, locks, pages, contents.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/pdf_host.rs -o <out> && <out>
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

use pdf::pages::{Document, Target};
use pdf::file::Refused;

/// MIND_CORPUS=<directory or file> MIND_OUT=<directory>: the first pages (MIND_PAGES, 2) of every PDF file as pictures of
/// MIND_DPI (100) dots an inch, to be compared with another reader's.
#[test]
#[ignore]
fn what_a_corpus_looks_like() {
    let root = std::path::PathBuf::from(std::env::var("MIND_CORPUS").unwrap());
    let out = std::path::PathBuf::from(std::env::var("MIND_OUT").unwrap());
    let of = |name: &str, own: f64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(own);
    let (first, count, dpi) = (of("MIND_FIRST", 1.0) as usize - 1, of("MIND_PAGES", 2.0) as usize, of("MIND_DPI", 100.0));
    let mut files = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(path) = stack.pop() { if path.is_dir() { for entry in std::fs::read_dir(path).unwrap() { stack.push(entry.unwrap().path()); } } else if path.extension().is_some_and(|e| e == "pdf") { files.push(path); } }
    files.sort();
    for path in files {
        let name = path.strip_prefix(&root).ok().filter(|name| !name.as_os_str().is_empty()).unwrap_or(std::path::Path::new(path.file_name().unwrap())).display().to_string().replace('/', "_");
        let Ok(book) = Document::open(std::fs::read(&path).unwrap(), b"") else { continue };
        let mut store = pdf::draw::Store::default();
        for (nth, page) in book.pages.iter().enumerate().skip(first).take(count) {
            let scale = dpi / 72.0;
            let size = page.size();
            let size = ((size.0 * scale).ceil() as i32, (size.1 * scale).ceil() as i32);
            if size.0 > 8000 || size.1 > 8000 { println!("{name} {} too large {size:?}", nth + 1); continue; }
            // The name goes out first: a page that never ends is known.
            use std::io::Write;
            print!("{name} {} ", nth + 1);
            std::io::stdout().flush().unwrap();
            let begun = std::time::Instant::now();
            let (layer, missing) = pdf::draw::page(&book.file, page, scale, [0, 0, size.0, size.1], &mut store, &|| true);
            println!("{} ms {missing:?}", begun.elapsed().as_millis());
            let mut data = format!("P6\n{} {}\n255\n", size.0, size.1).into_bytes();
            for dot in &layer.pixels { data.extend_from_slice(&dot.to_be_bytes()[1..]); }
            std::fs::write(out.join(format!("{name}-{}.ppm", nth + 1)), data).unwrap();
        }
    }
}

/// MIND_CORPUS=<directory>: what every PDF file under it says, a line each, to be compared with another reader's.
#[test]
#[ignore]
fn what_a_corpus_says() {
    let mut stack = vec![std::path::PathBuf::from(std::env::var("MIND_CORPUS").unwrap())];
    let mut files = Vec::new();
    while let Some(dir) = stack.pop() { for entry in std::fs::read_dir(dir).unwrap() { let path = entry.unwrap().path(); if path.is_dir() { stack.push(path); } else if path.extension().is_some_and(|e| e == "pdf") { files.push(path); } } }
    files.sort();
    for path in files {
        let data = std::fs::read(&path).unwrap();
        let begun = std::time::Instant::now();
        let said = match Document::open(data, b"") {
            Ok(book) => {
                let size = book.pages[0].size();
                let links: usize = (0..book.pages.len()).map(|page| book.links(page).iter().filter(|link| matches!(link.1, Target::Spot(_) | Target::Outside(_))).count()).sum();
                format!("pages={} size={:.2}x{:.2} locked={} contents={} links={links} title={:?}", book.pages.len(), size.0, size.1, book.file.is_protected(), book.contents().len(), book.told("Title"))
            }
            Err(Refused::Locked) => "a password".into(),
            Err(why) => format!("{why:?}"),
        };
        println!("{}\t{said}\t{}", path.display(), begun.elapsed().as_millis());
    }
}

/// MIND_WORDS=<words by commas>: which of them open the locked files of a corpus.
#[test]
#[ignore]
fn which_words_open_a_corpus() {
    let words = std::env::var("MIND_WORDS").unwrap();
    for line in std::fs::read_to_string(std::env::var("MIND_CORPUS").unwrap()).unwrap().lines() {
        let data = std::fs::read(line).unwrap();
        let said: Vec<String> = words.split(',').filter_map(|word| Document::open(data.clone(), word.as_bytes()).ok().map(|book| format!("{word}: {} pages, {:?}", book.pages.len(), book.told("Title")))).collect();
        println!("{line}\t{said:?}");
    }
}

// ---- Files made here ----

/// A file with these objects, numbered from 1, a table of the old kind and this in its trailer.
fn made(objects: &[&str], trailer: &str) -> Vec<u8> {
    let (mut out, mut places) = (b"%PDF-1.4\n".to_vec(), Vec::new());
    for (i, object) in objects.iter().enumerate() { places.push(out.len()); out.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).bytes()); }
    let table = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for place in places { out.extend(format!("{place:010} 00000 n \n").bytes()); }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R {trailer} >>\nstartxref\n{table}\n%%EOF\n", objects.len() + 1).bytes());
    out
}

/// The same objects in a stream of objects, with a table of the new kind.
fn packed(objects: &[&str], trailer: &str) -> Vec<u8> {
    let (mut heads, mut bodies) = (String::new(), String::new());
    for (i, object) in objects.iter().enumerate() { heads += &format!("{} {} ", i + 1, bodies.len()); bodies += object; bodies.push('\n'); }
    let (held, table) = (objects.len() + 1, objects.len() + 2);
    let mut out = b"%PDF-1.5\n".to_vec();
    let at = out.len();
    out.extend(format!("{held} 0 obj\n<< /Type /ObjStm /N {} /First {} /Length {} >>\nstream\n{heads}{bodies}\nendstream\nendobj\n", objects.len(), heads.len(), heads.len() + bodies.len()).bytes());
    let last = out.len();
    let mut rows = vec![0u8, 0, 0, 0];
    for i in 0..objects.len() { rows.extend([2, 0, held as u8, i as u8]); }
    rows.extend([1, (at >> 8) as u8, at as u8, 0]);
    rows.extend([1, (last >> 8) as u8, last as u8, 0]);
    let rows: String = rows.iter().map(|b| format!("{b:02x}")).collect();
    out.extend(format!("{table} 0 obj\n<< /Type /XRef /Size {} /W [1 2 1] /Root 1 0 R {trailer} /Filter /ASCIIHexDecode /Length {} >>\nstream\n{rows}\nendstream\nendobj\nstartxref\n{last}\n%%EOF\n", table + 1, rows.len()).bytes());
    out
}

/// Three pages under two branches, contents, names, links of each kind.
const BOOK: [&str; 16] = [
    "<< /Type /Catalog /Pages 2 0 R /Outlines 8 0 R /Dests << /Old [5 0 R /FitH 300] >> /Names << /Dests 12 0 R >> >>",
    "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 3 /MediaBox [0 0 200 400] /Resources << /Font << /F 1 0 R >> >> >>",
    "<< /Type /Page /Parent 2 0 R /Annots [13 0 R 14 0 R 15 0 R 16 0 R] >>",
    "<< /Type /Pages /Parent 2 0 R /Kids [5 0 R 6 0 R] /Count 2 /Rotate 90 >>",
    "<< /Type /Page /Parent 4 0 R /CropBox [10 20 900 220] >>",
    "<< /Type /Page /Parent 4 0 R /MediaBox [300 100 0 0] /Rotate -180 /UserUnit 2 /Resources << >> >>",
    "<< /Title <FEFF041A043D04380433043000200031> /Author (A\\. B\\240\\\nC \\(D\\) \\222) >>",
    "<< /Type /Outlines /First 9 0 R /Last 10 0 R /Count 3 >>",
    "<< /Title (First\n  part) /Parent 8 0 R /Next 10 0 R /First 11 0 R /Last 11 0 R /Dest [3 0 R /XYZ 0 390 null] >>",
    "<< /Title (Last) /Parent 8 0 R /Prev 9 0 R /A << /S /GoTo /D (two) >> >>",
    "<< /Title (Within) /Parent 9 0 R /Dest /Old >>",
    "<< /Kids [<< /Limits [(a) (n)] /Names [(a) [3 0 R /Fit]] >> << /Limits [(o) (z)] /Names [(one) [5 0 R /Fit] (two) << /D [6 0 R /FitR 1 2 3 4] >>] >>] >>",
    "<< /Type /Annot /Subtype /Link /Rect [20 30 10 40] /Dest (two) >>",
    "<< /Type /Annot /Subtype /Link /Rect [1 2 3 4] /A << /S /URI /URI (https://example.org/) >> >>",
    "<< /Type /Annot /Subtype /Text /Rect [1 2 3 4] /Dest (two) >>",
    "<< /Type /Annot /Subtype /Link /Rect [1 2 3 4] /A << /S /JavaScript /JS (app.alert\\(1\\)) >> >>",
];

fn look_at_the_book(book: &Document) {
    assert_eq!(book.pages.iter().map(|page| (page.size(), page.turned)).collect::<Vec<_>>(), [((200.0, 400.0), 0), ((200.0, 190.0), 1), ((600.0, 200.0), 2)]);
    assert!(book.file.value(&book.pages[0].resources).dict().unwrap().get("Font").dict().is_some());
    assert_eq!(book.pages[1].shown, [10.0, 20.0, 200.0, 220.0]);
    let own = book.file.value(&book.pages[2].resources);
    assert!(own.dict().unwrap().0.is_empty(), "a page's own resources stand in place of those above it");
    let (told, wrote) = (book.told("Title"), book.told("Author"));
    assert_eq!((told.as_str(), wrote.as_str()), ("Книга 1", "A. B€C (D) ™"));
    let spot = |page, top| Some(pdf::pages::Spot { page, top });
    let contents: Vec<_> = book.contents().into_iter().map(|line| (line.title, line.depth, line.place)).collect();
    assert_eq!(contents, [("First part".to_string(), 0, spot(0, Some(390.0))), ("Within".to_string(), 1, spot(1, Some(300.0))), ("Last".to_string(), 0, spot(2, Some(4.0)))]);
    assert_eq!(book.links(0), [([10.0, 30.0, 20.0, 40.0], Target::Spot(spot(2, Some(4.0)).unwrap())), ([1.0, 2.0, 3.0, 4.0], Target::Outside("https://example.org/".into()))]);
    assert!(book.links(1).is_empty() && book.links(99).is_empty());
}

#[test]
fn pages_contents_and_links_by_both_kinds_of_tables() {
    look_at_the_book(&Document::open(made(&BOOK, "/Info 7 0 R"), b"").unwrap());
    look_at_the_book(&Document::open(packed(&BOOK, "/Info 7 0 R"), b"").unwrap());
    // Bytes before the mark: the tables count from it, or from the file's first byte.
    look_at_the_book(&Document::open([&b"\r\nHTTP: a header\r\n"[..], &made(&BOOK, "/Info 7 0 R")].concat(), b"").unwrap());
}

#[test]
fn a_file_with_lost_tables_is_gone_through() {
    let whole = made(&BOOK, "/Info 7 0 R");
    let text = String::from_utf8(whole.clone()).unwrap();
    // The end cut off with the table; the root is found by what it is, the rest by numbers. What the trailer said is lost.
    let cut = Document::open(whole[..text.find("xref\n").unwrap()].to_vec(), b"").unwrap();
    assert_eq!((cut.pages.len(), cut.contents().len(), cut.told("Title")), (3, 3, String::new()));
    // The table points beside the objects.
    look_at_the_book(&Document::open(text.replace("%PDF-1.4\n", "%PDF-1.4\n%?\n").into_bytes(), b"").unwrap());
    look_at_the_book(&Document::open(text.replace("startxref\n", "startxref\n1").into_bytes(), b"").unwrap());
    // The table of the new kind is lost: the objects are in their stream.
    let new = packed(&BOOK, "/Info 7 0 R");
    let at = new.windows(9).rposition(|w| w == b"startxref").unwrap();
    look_at_the_book(&Document::open(new[..at].to_vec(), b"").unwrap());
    // The later of two objects with one number counts.
    let twice = text[..text.find("xref\n").unwrap()].to_string() + "3 0 obj << /Type /Page /MediaBox [0 0 7 7] >> endobj\n";
    assert_eq!(Document::open(twice.into_bytes(), b"").unwrap().pages[0].size(), (7.0, 7.0));
    // No tree of pages at all.
    let bare = Document::open(b"%PDF-1.1\n4 0 obj << /Type /Page /MediaBox [0 0 5 6] >> endobj 2 0 obj << /Type /Page >> endobj".to_vec(), b"").unwrap();
    assert_eq!(bare.pages.iter().map(|page| page.size()).collect::<Vec<_>>(), [(612.0, 792.0), (5.0, 6.0)]);
    for bad in [&b""[..], b"%PDF-", b"not a pdf file at all", b"%PDF-1.4\ntrailer << /Root 1 0 R >>"] { assert!(matches!(Document::open(bad, b""), Err(Refused::Damaged))); }
}

#[test]
fn objects_that_lead_to_themselves_end() {
    // Lengths by one another, a stream of objects within itself, a tree with itself below, contents in a ring, a name's value itself.
    let ring = made(&[
        "<< /Type /Catalog /Pages 2 0 R /Outlines << /First 6 0 R >> /Dests 9 0 R >>", "<< /Type /Pages /Kids [2 0 R 3 0 R 3 0 R] /Count 3 >>", "<< /Type /Page /Contents 4 0 R /Rotate 8 0 R >>",
        "<< /Length 5 0 R >>\nstream\nabc\nendstream", "<< /Length 4 0 R >>\nstream\nabcd\nendstream", "<< /Title (a) /Next 7 0 R /First 6 0 R >>", "<< /Title (b) /Next 6 0 R /Dest /x >>", "8 0 R", "<< /x /x >>",
        "<< /Type /ObjStm /N 1 /First 5 /Length 10 0 R >>\nstream\n10 0 5\nendstream",
    ], "");
    let book = Document::open(ring.clone(), b"").unwrap();
    assert_eq!((book.pages.len(), book.contents().len()), (2, 2));
    assert_eq!(book.file.unpacked(book.file.object(4).stream().unwrap(), 99).data, b"abc");
    let at = ring.windows(5).rposition(|w| w == b"xref\n").unwrap();
    assert_eq!(Document::open(ring[..at - 5].to_vec(), b"").unwrap().pages.len(), 2);
}

#[test]
fn values_and_words_as_programs_write_them() {
    use pdf::value::{number, Reader, Value};
    let one = |text: &str| Reader::new(text.as_bytes(), 0).value().and_then(Result::ok);
    for (text, n) in [("0", 0.0), ("-.5", -0.5), ("+17.", 17.0), ("--3", -3.0), ("1.25", 1.25), ("4.-5", 4.0), (".", 0.0), ("123456789012345678901234", 123456789012345678901234.0)] { assert!((number(text.as_bytes()).unwrap() - n).abs() <= n.abs() * 1e-15, "{text}"); }
    for text in ["-", "abc", "1e5", "0x1", ""] { assert_eq!(number(text.as_bytes()), None, "{text}"); }
    assert_eq!(one("/A#20b#zz").unwrap().name(), Some(&b"A b#zz"[..]));
    assert_eq!(one("<4 1 4>").unwrap().text(), Some(&b"A@"[..]));
    assert_eq!(one("(a(b)\\)\\061\\7\\\r\nc\r\nd)").unwrap().text(), Some(&b"a(b))1\x07c\nd"[..]));
    let list = one("[1 0 R 2 0 % a remark ]\n 3.0 0 R null true/x<<>>]").unwrap();
    assert_eq!(list.list().unwrap()[..3], [Value::Object(1), Value::Number(2.0), Value::Number(0.0)]);
    assert_eq!(list.list().unwrap().len(), 9, "{list:?}");
    // What closes nothing, what is never closed.
    assert_eq!(one("<< /A 1 /B >>").unwrap().dict().unwrap().get("A").number(), Some(1.0));
    assert_eq!(one("<< /A [1 2 /B 3").unwrap().dict().unwrap().get("A").list().unwrap().len(), 4);
    let deep = "[".repeat(100_000);
    assert!(one(&deep).is_some());
}

#[test]
fn streams_unpacked_each_way() {
    let file = pdf::file::File::open(made(&["<< /Pages << >> >>"], ""), b"").unwrap();
    let by = |way: &str, said: &str, data: &[u8]| {
        let value = |text: &str| pdf::value::Reader::new(text.as_bytes(), 0).value().unwrap().unwrap();
        let out = pdf::filter::apply(&file, data.to_vec(), value(way).list().unwrap(), &[value(said)], 1000, false);
        (out.data, out.whole, out.left.map(|left| left.0))
    };
    assert_eq!(by("[/AHx]", "null", b"48 65 6C6c 6F2>x"), (b"Hello ".to_vec(), true, None));
    assert_eq!(by("[/ASCII85Decode]", "null", b"87cURD]i,\"Ebo7~>"), (b"Hello World"[..].into(), true, None));
    assert_eq!(by("[/A85 /AHx]", "null", b"1bggB4o~>").0, b"AB");
    assert_eq!(by("[/RL]", "null", b"\x02abc\xFEd\x80zz"), (b"abcddd".to_vec(), true, None));
    // The example of the standard, 7.4.4.2.
    assert_eq!(by("[/LZW]", "null", &[0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01]), (vec![45, 45, 45, 45, 45, 65, 45, 45, 45, 66], true, None));
    // zlib's stored block of "abc", with a wrong checksum, and cut.
    let stored = [0x78, 0x01, 1, 3, 0, 0xFC, 0xFF, b'a', b'b', b'c', 0, 0, 0, 0];
    assert_eq!(by("[/Fl]", "null", &stored), (b"abc".to_vec(), true, None));
    assert_eq!(by("[/Fl]", "null", &stored[..9]).0, b"ab");
    // Rows foretold as in PNG: each way once; as in TIFF: by colours of 8, 4 and 16 bits.
    let rows: Vec<u8> = [[0, 1, 2, 3], [1, 1, 1, 1], [2, 1, 1, 1], [3, 1, 1, 1], [4, 1, 1, 1]].concat();
    let packed: Vec<u8> = [&[0x78, 0x01, 1, 20, 0, 235, 255][..], &rows].concat();
    assert_eq!(by("[/Fl]", "<< /Predictor 15 /Columns 3 >>", &packed).0, [1, 2, 3, 1, 2, 3, 2, 3, 4, 2, 3, 4, 3, 4, 5]);
    let tiff = |said: &str, data: &[u8]| by("[/Fl]", said, &[&[0x78, 0x01, 1, data.len() as u8, 0, !(data.len() as u8), 255][..], data].concat()).0;
    assert_eq!(tiff("<< /Predictor 2 /Columns 2 /Colors 3 >>", &[1, 2, 3, 1, 1, 255]), [1, 2, 3, 2, 3, 2]);
    assert_eq!(tiff("<< /Predictor 2 /Columns 4 /BitsPerComponent 4 >>", &[0x11, 0x1F]), [0x12, 0x32]);
    assert_eq!(tiff("<< /Predictor 2 /Columns 2 /BitsPerComponent 16 >>", &[0, 255, 0, 1]), [0, 255, 1, 0]);
    // What only pictures are packed in stays; what is not known gives nothing.
    assert_eq!(by("[/AHx /DCT]", "null", b"FFD8>"), (vec![0xFF, 0xD8], true, Some(pdf::filter::Kind::Jpeg)));
    assert_eq!(by("[/Mine]", "null", b"abc"), (Vec::new(), false, None));
    // No more than was asked for, whatever a stream becomes.
    assert_eq!(by("[/RL]", "null", &[0x81, b'x'].repeat(1000)).0.len(), 1000);
}

#[test]
fn locked_files_open_with_their_words() {
    for (name, user) in [("rc4-40", ""), ("rc4-128", "reader"), ("aes-128", ""), ("aes-256-old", ""), ("aes-256", "reader")] {
        let data = std::fs::read(format!("tests/data/read/pdf/{name}.pdf")).unwrap();
        for word in [user, "owner"] {
            let book = Document::open(data.clone(), word.as_bytes()).unwrap_or_else(|why| panic!("{name} by {word:?}: {why:?}"));
            assert_eq!((book.told("Title"), book.file.is_protected()), (format!("Locked with {name}"), true));
            let drawn = book.file.get(&book.pages[0].dict, "Contents");
            assert_eq!(book.file.unpacked(drawn.stream().unwrap(), 1000).data, b"BT /F1 24 Tf 40 100 Td (Behind a lock) Tj ET\n");
            assert_eq!(book.file.unpacked(book.file.object(7).stream().unwrap(), 1000).data, b"<x:xmpmeta/>");
        }
        assert!(matches!(Document::open(data.clone(), b"another"), Err(Refused::Locked)), "{name}");
        // Without its table too.
        let at = data.windows(6).position(|w| w == b"\nxref\n").unwrap();
        let lost = [&data[..at], &data[data.windows(7).position(|w| w == b"trailer").unwrap()..]].concat();
        assert_eq!(Document::open(lost, b"owner").unwrap().told("Title"), format!("Locked with {name}"));
    }
    let other = made(&["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] >>", "<< /Type /Page >>"], "/Encrypt << /Filter /Certificates /V 9 >>");
    assert!(matches!(Document::open(other, b""), Err(Refused::Unknown(name)) if name == "Certificates"));
}

/// Locks of the first kind with a word that is not Latin's: files have its bytes of a code page.
#[test]
fn old_locks_take_words_of_a_code_page() {
    const FILL: &[u8; 32] = b"\x28\xBF\x4E\x5E\x4E\x75\x8A\x41\x64\x00\x4E\x56\xFF\xFA\x01\x08\x2E\x2E\x00\xB6\xD0\x68\x3E\x80\x2F\x0C\xA9\xFE\x64\x53\x69\x7A";
    let rc4 = |key: &[u8], data: &[u8]| -> Vec<u8> {
        let mut state: Vec<u8> = (0..=255).collect();
        let mut j = 0u8;
        for i in 0..256 { j = j.wrapping_add(state[i]).wrapping_add(key[i % key.len()]); state.swap(i, j as usize); }
        let (mut i, mut j) = (0u8, 0u8);
        data.iter().map(|byte| { i = i.wrapping_add(1); j = j.wrapping_add(state[i as usize]); state.swap(i as usize, j as usize); byte ^ state[state[i as usize].wrapping_add(state[j as usize]) as usize] }).collect()
    };
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    for (word, bytes) in [("тайна", &b"\xF2\xE0\xE9\xED\xE0"[..]), ("clé", b"cl\xE9"), ("тайна", "тайна".as_bytes())] {
        let mut sum = md5::Md5::default();
        for part in [bytes, &FILL[..32 - bytes.len()], &[7; 32], &(-4i32).to_le_bytes(), b"name"] { sum.update(part); }
        let key = &sum.finish()[..5];
        let file = made(&["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] >>", "<< /Type /Page >>"], &format!("/ID [<{0}> <{0}>] /Encrypt << /Filter /Standard /V 1 /R 2 /P -4 /O <{1}> /U <{2}> >>", hex(b"name"), hex(&[7; 32]), hex(&rc4(key, FILL))));
        assert!(Document::open(file.clone(), word.as_bytes()).is_ok(), "{word}");
        for other in ["", "тайны", "日本"] { assert!(matches!(Document::open(file.clone(), other.as_bytes()), Err(Refused::Locked)), "{other}"); }
    }
}

/// Files with bytes changed, cut and doubled: each is opened or refused, and none runs away.
#[test]
fn damaged_files_are_opened_or_refused() {
    let mut whole = vec![made(&BOOK, "/Info 7 0 R"), packed(&BOOK, "/Info 7 0 R")];
    for name in ["rc4-40", "aes-128", "aes-256-old"] { whole.push(std::fs::read(format!("tests/data/read/pdf/{name}.pdf")).unwrap()); }
    let mut seed = 0x2545F491_4F6CDD1Du64;
    let mut next = |most: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 20) as usize % most };
    let (mut opened, mut refused) = (0, 0);
    for round in 0..6000 {
        let mut data = whole[round % whole.len()].clone();
        for _ in 0..1 + next(4) {
            let at = next(data.len());
            match next(5) {
                0 => data[at] = next(256) as u8,
                1 => data[at] = b"0123456789<>[]()/ R%"[next(20)],
                2 => data.truncate(at.max(12)),
                3 => { let end = (at + next(60)).min(data.len()); data.drain(at..end); }
                _ => { let end = (at + next(60)).min(data.len()); let piece = data[at..end].to_vec(); let to = next(data.len()); data.splice(to..to, piece); }
            }
            if data.len() < 12 { break; }
        }
        match Document::open(data, b"") {
            Ok(book) => { opened += 1; for page in 0..book.pages.len() { let _ = (book.links(page), book.pages[page].size()); } let _ = (book.contents(), book.told("Title")); for number in book.file.numbers() { if let Some(stream) = book.file.object(number).stream() { let _ = book.file.unpacked(stream, 1 << 16); } } }
            Err(_) => refused += 1,
        }
    }
    assert!(opened > 4000 && refused > 100, "{opened} opened, {refused} refused");
}
