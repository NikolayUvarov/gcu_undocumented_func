//! Pictures that go into the files `write` saves (258-APP-0350), for tests/write_screen_host.rs: which ones and under what names,
//! what the document has of them afterwards, and what other kinds of files have of them.
use super::*;
use crate::jpeg::Encoder;
use crate::package::Files;
use crate::pictures::{self, kind, size};
use crate::site::{Across, Down, Site, Wrap};
use std::cell::Cell;

thread_local! { static GONE: Cell<bool> = const { Cell::new(false) }; }

const LINES: &str = "<?xml version=\"1.0\"?>\n<!-- made by hand -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"2cm\" viewBox=\"0 0 40 20\"><path d=\"M0 0L40 20\"/></svg>";
/// A picture without loss of 40 by 24 dots; what says how its camera was held is behind its dots, and behind `much` else.
fn webp_photo(orientation: u8, much: usize) -> Vec<u8> {
    let plain = std::fs::read("tests/data/images/exact.webp").unwrap();
    let mut out = b"RIFF\0\0\0\0WEBPVP8X\x0A\0\0\0\x08\0\0\0\x27\0\0\x17\0\0".to_vec();
    out.extend(&plain[12..]);
    if much > 0 { out.extend(b"JUNK"); out.extend((much as u32).to_le_bytes()); out.extend(vec![0; much]); }
    out.extend(b"EXIF\x1A\0\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0");
    out.extend([orientation, 0, 0, 0, 0, 0, 0, 0]);
    let size = out.len() as u32 - 8;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    out
}
/// A photo of 32 by 16 dots, red on its left half; its camera was held so that it is to be turned clockwise.
fn photo(orientation: u8) -> Vec<u8> {
    let dots: Vec<u32> = (0..32 * 16).map(|at| if at % 32 < 16 { 0xE01010 } else { 0x1010E0 }).collect();
    let mut plain = Vec::new();
    Encoder::new(95).encode(&dots, 32, 16, 32, &mut plain);
    let mut tiff = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    tiff.extend([orientation, 0, 0, 0, 0, 0, 0, 0]);
    [&plain[..2], &[0xFF, 0xE1, 0, tiff.len() as u8 + 2], &tiff, &plain[2..]].concat()
}
fn beside(path: &str, most: usize) -> Option<Vec<u8>> {
    if GONE.with(Cell::get) { return None; }
    let mut bytes = match path {
        "ram:p.png" | "ram:other/P.PNG" | "ram:my cat.png" | "ram:кот.png" => CAT.to_vec(),
        "ram:photo.jpeg" => photo(6),
        "ram:lines.svg" => LINES.into(),
        "ram:few.gif" => b"GIF89a\x40\0\x20\0rest".to_vec(),
        "ram:notes.webp" => b"RIFF\x30\0\0\0WEBPVP8L\0\0\0\0\x2F\xC7\xC0\x18\0rest".to_vec(),
        path if path.ends_with(".webp") => std::fs::read(format!("tests/data/images/{}", &path[4..])).ok()?,
        "ram:notes.png" => b"no picture at all".to_vec(),
        "ram:huge.png" => { let mut huge = CAT.to_vec(); huge.resize(most.min(pictures::LARGEST + 2), 0); huge }
        _ => return None,
    };
    bytes.truncate(most);
    Some(bytes)
}
fn begun(text: &str) -> Screen { GONE.with(|gone| gone.set(false)); let mut s = open(text); (s.load, s.root) = (beside, "ram:".into()); s }
/// Saves it under a name; what was asked about is agreed to. Gives the file.
pub fn saved(s: &mut Screen, name: &str) -> Vec<u8> {
    let mut out = named(s, name);
    if s.status().contains("DIALOG=LEFT") { out = press(s, KEY_ENTER); }
    assert!(matches!(out, Outcome::Save { .. }), "{name}: {}", s.status());
    let mut file = Vec::new();
    let count = s.write(&mut |part| { file.extend_from_slice(part); Ok(()) }).unwrap();
    assert_eq!(count, file.len());
    s.saved(Ok(count));
    file
}
fn again(s: &mut Screen) -> Vec<u8> { assert!(matches!(press(s, f(4)), Outcome::Save { .. }), "{}", s.status()); let file = s.bytes().to_vec(); s.saved(Ok(file.len())); file }
pub fn opened(file: &[u8], path: &str) -> Screen {
    let mut s = Screen::new(Document::default());
    s.load = |_, _| None;
    s.root = "ram:".into();
    let (mut document, charset) = files::read(file).unwrap();
    if document.source.format != Format::Markdown { document.source.package = file.to_vec(); }
    let said = files::told(&document, charset);
    s.opened(document.clone(), File { path: path.into(), format: document.source.format, ..File::default() }, said);
    s
}
pub fn parts(file: &[u8]) -> Vec<String> { let files = Files::open(file, 1 << 26, "").unwrap(); files.archive.entries().map(|entry| entry.name.to_string()).filter(|name| name.contains("ictures/") || name.contains("media/")).collect() }
pub fn part(file: &[u8], name: &str) -> Vec<u8> { Files::open(file, 1 << 26, "").unwrap().read(name).unwrap().unwrap_or_else(|| panic!("no {name} but {:?}", parts(file))) }
pub fn words(file: &[u8], name: &str) -> String { String::from_utf8(part(file, name)).unwrap() }
/// The addresses of the pictures, in the order they are shown.
fn shown(document: &Document) -> Vec<String> { document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter_map(|run| match document.get(run.look.object) { Some(Thing::Image { from, .. }) => Some(from.clone()), _ => None }).collect() }

const TEXT: &str = "Two ![cat](p.png) and ![the same](p.png \"Cat\").\n\n![held](photo.jpeg) and ![drawn](lines.svg)\n\nOut there ![far](https://example.org/p.png), not there ![none](none.png), and ![no picture](notes.png).\n";

#[test]
fn pictures_go_into_an_odt_file() {
    let mut s = begun(TEXT);
    let first = saved(&mut s, "a.odt");
    assert!(s.status().ends_with(&format!("FILE=ram:a.odt SAID=Saved {} bytes, 3 pictures put in it, 2 left beside it", first.len())), "{}", s.status());
    assert_eq!(parts(&first), ["Pictures/p.png", "Pictures/photo.jpg", "Pictures/lines.svg"]);
    assert_eq!(part(&first, "Pictures/p.png"), CAT);
    let content = words(&first, "content.xml");
    assert_eq!(content.matches("xlink:href=\"Pictures/p.png\"").count(), 2);
    assert!(content.contains("xlink:href=\"https://example.org/p.png\"") && content.contains("xlink:href=\"../none.png\""), "{content}");
    // 40 by 24 dots at 96 an inch; the photo as it is seen, 16 by 32; and 2 cm by 1.
    for size in ["svg:width=\"0.4167in\" svg:height=\"0.2500in\"", "svg:width=\"0.1667in\" svg:height=\"0.3333in\"", "svg:width=\"0.7917in\" svg:height=\"0.3958in\""] { assert!(content.contains(size), "{size}: {content}"); }
    let manifest = words(&first, "META-INF/manifest.xml");
    for (name, media) in [("p.png", "image/png"), ("photo.jpg", "image/jpeg"), ("lines.svg", "image/svg+xml")] { assert_eq!(manifest.matches(&format!("<manifest:file-entry manifest:full-path=\"Pictures/{name}\" manifest:media-type=\"{media}\"/>")).count(), 1, "{manifest}"); }
    assert_eq!(shown(&files::read(&first).unwrap().0), ["Pictures/p.png", "Pictures/p.png", "Pictures/photo.jpg", "Pictures/lines.svg", "https://example.org/p.png", "none.png", "notes.png"]);
    // The document goes on having them when the files beside it are gone.
    GONE.with(|gone| gone.set(true));
    typed(&mut s, "x");
    let second = again(&mut s);
    assert!(s.status().ends_with(&format!("SAID=Saved {} bytes, 2 pictures left beside it", second.len())), "{}", s.status());
    assert_eq!(parts(&second), parts(&first));
    for name in parts(&first) { assert_eq!(part(&second, &name), part(&first, &name)); }
    assert_eq!(s.editor.document.source.picture("p.png", 8), Some(CAT[..8].to_vec()));
    // What was not saved is of that file, whose pictures have other names.
    let (kept, _) = crate::packed::unpack(&crate::packed::pack(&s.editor.document, s.editor.cursor())).unwrap();
    assert!(kept.same(&files::read(&second).unwrap().0));
}

#[test]
fn a_photo_is_turned_for_good() {
    for orientation in 1..=8 {
        let bytes = photo(orientation);
        let mut document = Document::default();
        document.paragraphs = crate::blocks::read("![a](a.jpg)\n").unwrap().paragraphs;
        document.things = vec![Thing::Image { from: "a.jpg".into(), words: "a".into(), title: String::new(), width: 0, site: None, pose: Default::default() }];
        let file = files::written(&document, Format::Odt, None, &|_, most| Some(bytes[..bytes.len().min(most)].to_vec()), NOWHERE).unwrap().bytes;
        let there = part(&file, "Pictures/a.jpg");
        if orientation == 1 { assert_eq!(there, bytes); continue; }
        assert_eq!(crate::exif::read(&there).turn, crate::exif::Turn::default());
        let turn = crate::exif::Turn::of(u32::from(orientation));
        assert_eq!(size(&there), Some(if turn.quarters & 1 == 1 { (16, 32) } else { (32, 16) }));
        // Every dot is where the photo has it when it is shown as its camera was held.
        let decoded = |bytes: &[u8]| crate::picture::Picture::decode(bytes, 0, (100, 100), &mut || {}).unwrap();
        let (now, was) = (decoded(&there), decoded(&bytes));
        let way = turn.way((32, 16));
        for y in 0..now.height { for x in 0..now.width {
            let (a, b) = (now.dots[y * now.width + x], was.dots[(way.first + x as isize * way.across + y as isize * way.down) as usize]);
            // Where the colours meet they run into each other.
            let near = |shift: u32| ((a >> shift & 255) as i32 - (b >> shift & 255) as i32).abs() < 90;
            assert!(near(16) && near(8) && near(0), "{orientation} at {x}, {y}: {a:06x} {b:06x}");
        } }
    }
}

/// No office program looks at how the camera of a WebP was held: it goes into a file as it is seen, once (000-APP-0398).
#[test]
fn a_webp_is_turned_for_good() {
    let decoded = |bytes: &[u8]| crate::picture::Picture::decode(bytes, 0, (4096, 4096), &mut || {}).unwrap();
    for (orientation, much) in (1..=8).map(|way| (way, 0)).chain([(6, 600 << 10)]) {
        let bytes = webp_photo(orientation, much);
        let load = |_: &str, most: usize| Some(bytes[..bytes.len().min(most)].to_vec());
        let mut document = Document::default();
        document.paragraphs = crate::blocks::read("![a](a.webp)\n").unwrap().paragraphs;
        document.things = vec![Thing::Image { from: "a.webp".into(), words: "a".into(), title: String::new(), width: 0, site: None, pose: Default::default() }];
        let turn = crate::exif::Turn::of(u32::from(orientation));
        let was = decoded(&bytes);
        let way = turn.way((was.width, was.height));
        for (to, folder) in [(Format::Odt, "Pictures/"), (Format::Docx, "word/media/")] {
            let file = files::written(&document, to, None, &load, NOWHERE).unwrap().bytes;
            // It is no other than it was if it needs no turning.
            if (orientation, to) == (1, Format::Odt) { assert_eq!(part(&file, "Pictures/a.webp"), bytes); continue; }
            let now = decoded(&part(&file, &format!("{folder}a.png")));
            assert_eq!((now.width, now.height), turn.size((was.width, was.height)), "{orientation}");
            for y in 0..now.height { for x in 0..now.width { assert_eq!(now.dots[y * now.width + x], was.dots[(way.first + x as isize * way.across + y as isize * way.down) as usize], "{orientation} at {x}, {y}"); } }
            // Its frame has the sides that it is seen with.
            let main = String::from_utf8(part(&file, if to == Format::Odt { "content.xml" } else { "word/document.xml" })).unwrap();
            let sides = [("svg:width=\"", "svg:height=\""), ("cx=\"", "cy=\"")][usize::from(to == Format::Docx)];
            let side = |name: &str| main.split_once(name).unwrap().1.split(|c: char| c != '.' && !c.is_ascii_digit()).next().unwrap().parse::<f64>().unwrap();
            assert_eq!(side(sides.0) > side(sides.1), now.width > now.height, "{orientation}: {main}");
            // One that lies in a file is shown as it lies there, and so it goes into the other.
            let mut again = files::read(&file).unwrap().0;
            again.source.package = file;
            let other = files::written(&again, if to == Format::Odt { Format::Docx } else { Format::Odt }, None, &|_, _| None, NOWHERE).unwrap().bytes;
            assert_eq!(decoded(&part(&other, &format!("{}a.png", if to == Format::Odt { "word/media/" } else { "Pictures/" }))).dots, now.dots);
        }
    }
    // One of another program lies in its .odt file with what its camera said, and is shown so there: it goes into a .docx file as it lies.
    let mut document = Document::default();
    document.paragraphs = crate::blocks::read("![a](a.webp)\n").unwrap().paragraphs;
    document.things = vec![Thing::Image { from: "a.webp".into(), words: "a".into(), title: String::new(), width: 0, site: None, pose: Default::default() }];
    let (upright, held) = (webp_photo(1, 0), webp_photo(6, 0));
    let mut file = files::written(&document, Format::Odt, None, &|_, most| Some(upright[..upright.len().min(most)].to_vec()), NOWHERE).unwrap().bytes;
    let sum = |bytes: &[u8]| mind::zip::crc32_update(0, bytes).to_le_bytes();
    for (old, new) in [(&upright[..], &held[..]), (&sum(&upright), &sum(&held))] {
        let places: Vec<usize> = file.windows(old.len()).enumerate().filter(|(_, part)| *part == old).map(|(at, _)| at).collect();
        assert_eq!(places.len(), if old.len() == 4 { 2 } else { 1 });
        for at in places { file[at..at + new.len()].copy_from_slice(new); }
    }
    let mut document = files::read(&file).unwrap().0;
    assert_eq!(part(&file, "Pictures/a.webp"), held);
    document.source.package = file;
    let docx = files::written(&document, Format::Docx, None, &|_, _| None, NOWHERE).unwrap().bytes;
    assert_eq!(decoded(&part(&docx, "word/media/a.png")).dots, decoded(&held).dots);
}

#[test]
fn pictures_go_from_one_kind_of_file_into_the_other() {
    let mut s = begun(TEXT);
    let odt = saved(&mut s, "a.odt");
    // Nothing is beside any of these.
    let mut s = opened(&odt, "ram:a.odt");
    assert_eq!(named(&mut s, "b.docx"), Outcome::Redraw);
    has(&mut s, "pictures that are inside of the document");
    let Outcome::Save { .. } = press(&mut s, KEY_ENTER) else { panic!("{}", s.status()) };
    let docx = s.bytes().to_vec();
    assert_eq!(parts(&docx), ["word/media/p.png", "word/media/photo.jpg"]);
    for name in ["p.png", "photo.jpg"] { assert_eq!(part(&docx, &format!("word/media/{name}")), part(&odt, &format!("Pictures/{name}"))); }
    let types = words(&docx, "[Content_Types].xml");
    for (end, media) in [("png", "image/png"), ("jpg", "image/jpeg")] { assert_eq!(types.matches(&format!("<Default Extension=\"{end}\" ContentType=\"{media}\"/>")).count(), 1, "{types}"); }
    let leads = words(&docx, "word/_rels/document.xml.rels");
    assert_eq!((leads.matches("Target=\"/word/media/").count(), leads.matches("TargetMode=\"External\"").count()), (2, 4), "{leads}");
    assert_eq!(words(&docx, "word/document.xml").matches("<a:blip r:embed=").count(), 3);
    // And back, with nothing lost of what the .docx file has.
    let mut s = opened(&docx, "ram:b.docx");
    let back = saved(&mut s, "c.odt");
    assert_eq!(parts(&back), ["Pictures/p.png", "Pictures/photo.jpg"]);
    assert!(s.status().contains(", 2 pictures put in it"), "{}", s.status());
    // Once it is that file's, what was not saved finds them there.
    let (kept, _) = crate::packed::unpack(&crate::packed::pack(&s.editor.document, s.editor.cursor())).unwrap();
    assert_eq!(shown(&kept)[..3], ["Pictures/p.png", "Pictures/p.png", "Pictures/photo.jpg"]);
}

/// 000-APP-0394: Word shows no WebP: a photo goes into its file as a JPEG, and what is exact or clear in places as a PNG.
#[test]
fn webp_pictures_go_into_a_word_file_as_kinds_it_shows() {
    let all = [("usual", "jpg"), ("rough", "jpg"), ("sharp", "jpg"), ("veiled", "png"), ("thin", "png"), ("exact", "png"), ("smooth", "png"), ("few", "png"), ("two", "png"), ("clear", "png"), ("moves", "png")];
    let text: String = all.iter().map(|(name, _)| format!("![{name}]({name}.webp)\n\n")).chain(["![none](notes.webp)\n".into()]).collect();
    let mut s = begun(&text);
    let docx = saved(&mut s, "a.docx");
    assert!(s.status().contains(", 11 pictures put in it, 1 left beside it"), "{}", s.status());
    assert_eq!(parts(&docx), all.map(|(name, end)| format!("word/media/{name}.{end}")));
    let types = words(&docx, "[Content_Types].xml");
    assert!(types.contains("ContentType=\"image/png\"") && types.contains("ContentType=\"image/jpeg\"") && !types.contains("webp"), "{types}");
    if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/webp.docx"), &docx).unwrap(); }
    // Saved again, the file has them as it had.
    typed(&mut s, "x");
    let more = again(&mut s);
    assert_eq!(parts(&more), parts(&docx));
    for name in parts(&docx) { assert!(part(&more, &name) == part(&docx, &name), "{name}"); }
    // The same pictures as an OpenDocument text has, which keeps them as they are.
    let odt = saved(&mut begun(&text), "a.odt");
    assert_eq!(parts(&odt)[..11], all.map(|(name, _)| format!("Pictures/{name}.webp")));
    for (name, end) in all {
        let (was, now) = (part(&odt, &format!("Pictures/{name}.webp")), part(&docx, &format!("word/media/{name}.{end}")));
        assert_eq!((was == std::fs::read(format!("tests/data/images/{name}.webp")).unwrap(), size(&now)), (true, size(&was)), "{name}");
        let one = crate::webp::Pictures::open(&was, 4096).unwrap().next().unwrap().unwrap();
        let (wide, high) = crate::webp::size(&was).unwrap();
        let mut dots = vec![0u32; wide * high];
        one.rows(&mut |y, row| dots[(one.top + y) * wide + one.left..][..one.wide].copy_from_slice(row)).unwrap();
        if end == "png" {
            let png = crate::png::Png::open(&now, 4096).unwrap();
            let mut there = Vec::new();
            png.rows(&mut |_, row| there.extend(png.pixels(row).map(|[r, g, b, a]| u32::from_be_bytes([a, r, g, b])))).unwrap();
            assert_eq!((there == dots, png.colour), (true, if dots.iter().any(|dot| dot >> 24 < 255) { 6 } else { 2 }), "{name}");
        } else {
            let there = crate::picture::Picture::decode(&now, 0, (wide, high), &mut || {}).unwrap().dots;
            let far: u64 = there.iter().zip(&dots).map(|(a, b)| [16, 8, 0].iter().map(|by| u64::from((a >> by & 255).abs_diff(b >> by & 255))).sum::<u64>()).sum();
            assert!(there.len() == dots.len() && far < 12 * 3 * dots.len() as u64, "{name}: {far} of {}", dots.len());
        }
    }
    // Out of the OpenDocument text they go into a Word file in the same way, with nothing beside; the damaged one cannot.
    let mut s = opened(&odt, "ram:a.odt");
    let other = saved(&mut s, "b.docx");
    assert_eq!(parts(&other), parts(&docx));
    for name in parts(&docx) { assert!(part(&other, &name) == part(&docx, &name), "{name}"); }
}

#[test]
fn what_a_file_has_stays_as_it_is() {
    // A link that the file has stays one; what is put beside it goes into the file.
    let odt = files::written(&crate::blocks::read("Here ![a](p.png) and\n\nthere.\n").unwrap(), Format::Odt, None, &|_, _| None, NOWHERE).unwrap().bytes;
    let mut s = opened(&odt, "ram:a.odt");
    s.load = beside;
    GONE.with(|gone| gone.set(false));
    let same = again(&mut s);
    assert_eq!((parts(&same).len(), words(&same, "content.xml")), (0, words(&odt, "content.xml")));
    s.key(key(KEY_END, MOD_CTRL));
    s.editor.set_image(Thing::Image { from: "p.png".into(), words: "new".into(), title: String::new(), width: 0, site: None, pose: Default::default() }).unwrap();
    let more = again(&mut s);
    let content = words(&more, "content.xml");
    assert_eq!((parts(&more), content.matches("\"../p.png\"").count(), content.matches("\"Pictures/p.png\"").count()), (vec!["Pictures/p.png".to_string()], 1, 1), "{content}");
    // The next one has another name, whatever the letters' size, and a file that has one already keeps it.
    let mut s = opened(&more, "ram:a.odt");
    s.load = beside;
    s.key(key(KEY_END, MOD_CTRL));
    s.editor.set_image(Thing::Image { from: "other/P.PNG".into(), words: "new".into(), title: String::new(), width: 30, site: None, pose: Default::default() }).unwrap();
    let more = again(&mut s);
    assert_eq!(parts(&more), ["Pictures/P-2.png", "Pictures/p.png"]);
    assert!(words(&more, "content.xml").contains("style:rel-width=\"30%\"") && s.status().contains(", 1 picture put in it"), "{}", s.status());
    // The same in a .docx file.
    let docx = files::written(&crate::blocks::read("Here ![a](p.png).\n").unwrap(), Format::Docx, None, &|_, _| None, NOWHERE).unwrap().bytes;
    let mut s = opened(&docx, "ram:a.docx");
    s.load = beside;
    s.key(key(KEY_END, MOD_CTRL));
    s.editor.set_image(Thing::Image { from: "few.gif".into(), words: "new".into(), title: String::new(), width: 0, site: None, pose: Default::default() }).unwrap();
    let more = again(&mut s);
    let leads = words(&more, "word/_rels/document.xml.rels");
    assert!(parts(&more) == ["word/media/few.gif"] && leads.contains("Target=\"p.png\" TargetMode=\"External\"") && leads.contains("Target=\"/word/media/few.gif\"/>"), "{leads}");
    // 64 by 32 dots.
    assert!(words(&more, "word/document.xml").contains("<wp:extent cx=\"609600\" cy=\"304800\"/>"));
}

#[test]
fn names_and_kinds_are_told_by_what_a_picture_is() {
    let mut s = begun("![a](my%20cat.png) ![b](кот.png) ![c](p.png) ![d](other/P.PNG) ![e](few.gif) ![f](huge.png)\n");
    let file = saved(&mut s, "a.odt");
    assert_eq!(parts(&file), ["Pictures/my-cat.png", "Pictures/picture.png", "Pictures/p-2.png", "Pictures/P-3.png", "Pictures/few.gif"].map(|name| if name.contains("p-2") { "Pictures/p.png" } else if name.contains("P-3") { "Pictures/P-2.png" } else { name }));
    assert!(s.status().contains(", 5 pictures put in it, 1 left beside it"), "{}", s.status());
    for (head, end, dots) in [(&b"GIF87a\x01\0\x02\0"[..], "gif", Some((1, 2))), (b"II*\0\x08\0\0\0", "tif", None), (b"MM\0*\0\0\0\x08", "tif", None), (b"RIFF\0\0\0\0WEBPVP8 ", "webp", None),
        (b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0\x30\0\0\x9D\x01\x2A\xC8\0\x64\0", "webp", Some((200, 100))), (b"RIFF\0\0\0\0WEBPVP8X\x0A\0\0\0\0\0\0\0\xC7\0\0\x63\0\0", "webp", Some((200, 100))), (b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2F\xC7\xC0\x18\0", "webp", Some((200, 100))),
        (b"MM\0*\0\0\0\x08\0\x02\x01\0\0\x03\0\0\0\x01\0\xC8\0\0\x01\x01\0\x04\0\0\0\x01\0\0\0\x64", "tif", Some((200, 100))),
        (LINES.as_bytes(), "svg", Some((76, 38))), (b"<svg width='10' height='5pt'/>", "svg", Some((10, 7))), (b"<svg viewBox='0,0 30 60'/>", "svg", Some((30, 60))), (b"<svg width='100%'/>", "svg", None)] {
        assert_eq!((kind(head).map(|kind| kind.end), size(head)), (Some(end), dots));
    }
    let mut wmf = vec![0xD7, 0xCD, 0xC6, 0x9A, 0, 0];
    for n in [0i16, 0, 1440, 720, 1440] { wmf.extend(n.to_le_bytes()); }
    assert_eq!(size(&wmf), Some((96, 48)));
    let bare = [1, 0, 9, 0, 0, 3, 0x7C, 0x10, 4, 0, 4, 0, 0x16, 0x10, 0, 0, 0, 0, 0x16, 0x10, 0, 0];
    assert!(kind(&bare).is_some_and(|kind| kind.end == "wmf") && size(&bare).is_none());
    let mut emf = vec![1, 0, 0, 0];
    emf.resize(24, 0);
    for n in [0i32, 0, 2540, 5080] { emf.extend(n.to_le_bytes()); }
    emf.extend(b" EMF");
    assert_eq!((kind(&emf).unwrap().media, size(&emf)), ("image/x-emf", Some((96, 192))));
    for none in [&b""[..], b"<html/>", b"text", b"<", b"BM", b"\x89PNG", b"GIF"] { assert_eq!(kind(none).and_then(|_| size(none)), None); }
}

#[test]
fn a_web_page_has_the_pictures_of_its_file() {
    let mut s = begun(TEXT);
    let page = String::from_utf8(saved(&mut s, "a.html")).unwrap();
    assert!(page.contains("<img src=\"p.png\"") && !page.contains("data:"), "{page}");
    let odt = saved(&mut s, "a.odt");
    let mut s = opened(&odt, "ram:a.odt");
    let page = String::from_utf8(saved(&mut s, "a.html")).unwrap();
    assert_eq!((page.matches("<img src=\"data:image/png;base64,iVBORw0KGgo").count(), page.matches("<img src=\"data:image/jpeg;base64,/9j/").count(), page.matches("<img src=\"data:image/svg+xml;base64,").count()), (2, 1, 1));
    assert!(page.contains("<img src=\"https://example.org/p.png\"") && page.ends_with("</body>\n</html>\n"));
    // Those that no browser shows are told of, and their words stay.
    let tiff: &dyn Fn(&str, usize) -> Option<Vec<u8>> = &|_, _| Some(b"II*\0\x08\0\0\0\0\0".to_vec());
    let odt = files::written(&crate::blocks::read("See ![the plan](plan.tif).\n").unwrap(), Format::Odt, None, tiff, NOWHERE).unwrap().bytes;
    let mut s = opened(&odt, "ram:a.odt");
    assert_eq!(named(&mut s, "a.html"), Outcome::Redraw);
    has(&mut s, "pictures of a kind that browsers do not show, whose words stay");
    assert!(matches!(press(&mut s, KEY_ENTER), Outcome::Save { .. }));
    assert!(String::from_utf8(s.bytes().to_vec()).unwrap().contains("<p>See the plan.</p>"));
}

#[test]
fn a_web_page_has_drawn_pictures_as_dots() {
    // Left red and right green, 2 inches wide and 1 high.
    let red_and_green: pictures::Load = &|_, _| { let mut all = crate::metafile_files::Wmf::new(); all.pen(0, 5, 0, 0).brush(1, 0xC8_141E).say(0x41B, &[1000, 1000, 0, 0]).brush(2, 0x00_A000).say(0x41B, &[1000, 2000, 0, 1000]); Some(all.file()) };
    let held = |page: &str| {
        let data = page.split("<img src=\"data:image/png;base64,").nth(1).unwrap_or_else(|| panic!("{page}"));
        let (data, rest) = data.split_once('"').unwrap();
        let (mut dots, own) = (Vec::new(), rest.split_once("/>").unwrap().0.to_string());
        let size = crate::png::decode(&crate::mime::base64_decode(data.as_bytes()).unwrap(), 0, 4096, &mut |_, row| dots.extend_from_slice(row)).unwrap();
        assert_eq!(size, (600, 300));
        let at = |x: usize, y: usize| dots[y * 600 + x];
        assert_eq!([at(0, 0), at(298, 299), at(301, 0), at(599, 299)], [0xC8_141E, 0xC8_141E, 0x00_A000, 0x00_A000]);
        own
    };
    // As wide as the document says, and else as the picture does, whose dots here are finer.
    for (text, wide) in [("{width=40%}", "width:40%"), ("", "width:192px")] {
        let mut document = files::read(format!("---\nwrite: 2\n---\n\nSee ![the plan](plan.wmf){text}.\n").as_bytes()).unwrap().0;
        document.source.album.insert("plan.wmf".into(), pictures::Taken { name: String::new(), bytes: red_and_green("", 0).map(Into::into), brought: true });
        let own = held(&crate::hypertext::page(&document, "a.html", &|from| from.into(), &|_| None, crate::hypertext::BARE).text);
        assert!(own.contains("alt=\"the plan\"") && own.contains(wide), "{own}");
    }
    // The same out of an office file, and one that cannot be drawn has its words.
    let odt = |load: pictures::Load| files::written(&crate::blocks::read("See ![the plan](plan.wmf).\n").unwrap(), Format::Odt, None, load, NOWHERE).unwrap().bytes;
    held(&String::from_utf8(saved(&mut opened(&odt(red_and_green), "ram:a.odt"), "a.html")).unwrap());
    let mut s = opened(&odt(&|_, _| Some(crate::metafile_files::Emf::new().file()[..108].to_vec())), "ram:a.odt");
    assert_eq!(named(&mut s, "a.html"), Outcome::Redraw);
    has(&mut s, "pictures of a kind that browsers do not show, whose words stay");
}

#[test]
fn a_file_with_pictures_has_bounds() {
    // Three of 20 MiB: two fit, and the third stays beside the file.
    let large: &dyn Fn(&str, usize) -> Option<Vec<u8>> = &|_, most| { let mut large = CAT.to_vec(); large.resize(20 << 20, 7); large.truncate(most); Some(large) };
    let document = crate::blocks::read("![a](a.png) ![b](b.png) ![c](c.png)\n").unwrap();
    for (format, main) in [(Format::Odt, "content.xml"), (Format::Docx, "word/_rels/document.xml.rels")] {
        let written = files::written(&document, format, None, large, NOWHERE).unwrap();
        assert!((written.album.len(), written.outside) == (2, 1) && written.bytes.len() < pictures::LIMIT && written.lost.is_none());
        assert!(words(&written.bytes, main).contains("c.png\"") && parts(&written.bytes).len() == 2);
        assert!(files::read(&written.bytes).is_ok());
    }
}

/// A file with one of its parts changed.
pub fn with(file: &[u8], name: &str, change: &dyn Fn(String) -> String) -> Vec<u8> {
    let files = Files::open(file, 1 << 26, "").unwrap();
    let mut out = crate::deflate::Archive::new(None);
    for entry in files.archive.entries() { let bytes = files.read(entry.name).unwrap().unwrap(); out.file(entry.name, entry.name != "mimetype"); out.write(&if entry.name == name { change(String::from_utf8_lossy(&bytes).into()).into_bytes() } else { bytes }); }
    out.finish()
}

#[test]
fn parts_are_declared_as_the_file_does() {
    // An end of a name that the file says something else of, one that it writes otherwise, and names of XML with another beginning.
    let docx = files::written(&crate::blocks::read("a\n").unwrap(), Format::Docx, None, &|_, _| None, NOWHERE).unwrap().bytes;
    let odt = files::written(&crate::blocks::read("a\n").unwrap(), Format::Odt, None, &|_, _| None, NOWHERE).unwrap().bytes;
    let put = |file: &[u8]| {
        let mut document = files::read(file).unwrap().0;
        document.source.package = file.to_vec();
        let mut editor = crate::editing::Editor::new(document);
        editor.paste(&crate::blocks::read("![a](p.png) ![b](few.gif) ![c](photo.jpeg)\n").unwrap()).unwrap();
        let format = editor.document.source.format;
        GONE.with(|gone| gone.set(false));
        files::written(&editor.document, format, None, &|from, most| beside(&format!("ram:{from}"), most), NOWHERE).unwrap().bytes
    };
    let there = with(&docx, "[Content_Types].xml", &|types| types.replacen("<Default ", "<Default Extension=\"PNG\" ContentType=\"image/png\"/><Default Extension=\"gif\" ContentType=\"image/x-other\"/><Default ", 1));
    let types = words(&put(&there), "[Content_Types].xml");
    assert!(!types.contains("Extension=\"png\"") && types.contains("<Override PartName=\"/word/media/few.gif\" ContentType=\"image/gif\"/>") && types.contains("<Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>"), "{types}");
    let there = with(&odt, "META-INF/manifest.xml", &|all| all.replace("manifest:", "m:").replace("xmlns:manifest", "xmlns:m").replace("xmlns:m:1.0", "xmlns:manifest:1.0"));
    let all = words(&put(&there), "META-INF/manifest.xml");
    assert!(all.contains("<m:file-entry m:full-path=\"Pictures/few.gif\" m:media-type=\"image/gif\"/>") && !all.contains("<manifest:"), "{all}");
}

thread_local! { static DISK: std::cell::RefCell<std::collections::BTreeMap<String, Vec<u8>>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) }; }
pub fn on_disk(path: &str, most: usize) -> Option<Vec<u8>> { DISK.with(|disk| disk.borrow().get(path).map(|bytes| bytes[..bytes.len().min(most)].to_vec())) }
pub fn puts(path: &str, bytes: &[u8]) { DISK.with(|disk| disk.borrow_mut().insert(path.into(), bytes.to_vec())); }
/// A file is no more.
pub fn gone(path: &str) { DISK.with(|disk| disk.borrow_mut().remove(path)); }
fn names() -> Vec<String> { DISK.with(|disk| disk.borrow().keys().cloned().collect()) }
/// Another document in the same window.
pub fn turned_to(s: &mut Screen, path: &str) {
    let file = on_disk(path, usize::MAX).unwrap();
    opens(s, &file, path);
    if s.editor.document.source.format == Format::Docx { s.editor.document.source.package = file; }
}
/// A window over the disk with a document of it.
pub fn at(path: &str) -> Screen { let mut s = Screen::new(Document::default()); (s.load, s.root) = (on_disk, "ram:".into()); turned_to(&mut s, path); s }
/// Saves it, with all that is written beside it; gives how many pictures were.
pub fn stored(s: &mut Screen, path: &str) -> usize {
    let mut out = named(s, path);
    while matches!(out, Outcome::Redraw) && s.waits() { assert!(!s.status().contains("DIALOG=FORM"), "{}", s.status()); out = press(s, KEY_ENTER); }
    let Outcome::Save { path, .. } = out else { panic!("{}", s.status()) };
    let beside: Vec<(String, Vec<u8>)> = s.beside().map(|(path, bytes)| (path, bytes.to_vec())).collect();
    for (path, bytes) in &beside { puts(path, bytes); }
    let mut file = Vec::new();
    let count = s.write(&mut |part| { file.extend_from_slice(part); Ok(()) }).unwrap();
    puts(&path, &file);
    s.saved(Ok(count));
    beside.len()
}
/// What each picture of a document shows, as the pages and the files have it.
fn seen(s: &Screen) -> Vec<Option<Vec<u8>>> { shown(&s.editor.document).iter().map(|from| s.editor.document.source.picture(from, usize::MAX).or_else(|| s.picture(from, usize::MAX))).collect() }
pub fn copied(s: &mut Screen) { s.key(letter('a', MOD_CTRL)); s.key(letter('c', MOD_CTRL)); }
pub fn pasted(s: &mut Screen) { s.key(key(KEY_END, MOD_CTRL)); s.key(letter('v', MOD_CTRL)); }

/// Two files with pictures of one name, `Pictures/p.png` or `word/media/p.png`.
fn two() -> (Vec<u8>, Vec<u8>) {
    DISK.with(|disk| disk.borrow_mut().clear());
    let other = photo(1);
    for (path, bytes) in [("ram:a/one", CAT), ("ram:b/two", &other)] {
        for format in [Format::Odt, Format::Docx] {
            let bytes = files::written(&crate::blocks::read("Look: ![it](p.png) and [there](o.md) and [here](#x).\n").unwrap(), format, None, &|_, most| Some(bytes[..bytes.len().min(most)].to_vec()), NOWHERE).unwrap().bytes;
            puts(&format!("{path}{}", files::end(format)), &bytes);
        }
        puts(&format!("{path}.md"), b"Look: ![it](p.png) and [there](o.md) and [here](#x).\n");
        puts(&format!("{}/p.png", &path[..5]), bytes);
    }
    (CAT.to_vec(), other)
}

#[test]
fn a_copy_brings_its_pictures() {
    for from in ["odt", "docx", "md"] { for to in ["odt", "docx", "md"] {
        let (one, two) = two();
        let mut s = at(&format!("ram:a/one.{from}"));
        copied(&mut s);
        // Another document between them does not take part, though it has a picture of that name.
        turned_to(&mut s, "ram:b/two.docx");
        turned_to(&mut s, &format!("ram:b/two.{to}"));
        pasted(&mut s);
        let wanted = [Some(two), Some(one)];
        assert!(seen(&s) == wanted, "{from} into {to}: {:?}", shown(&s.editor.document));
        let links: Vec<&str> = s.editor.document.things.iter().filter_map(|thing| match thing { Thing::Link { to, .. } => Some(to.as_str()), _ => None }).collect();
        assert!(links.contains(&"../a/o.md") && links.contains(&"#x"), "{links:?}");
        // Once more: it is the same one.
        pasted(&mut s);
        assert!(seen(&s)[2] == wanted[1]);
        let names = shown(&s.editor.document);
        assert!(names[1] == names[2] && names[0] != names[1], "{names:?}");
        // In its own kind of file, in the other ones, and read again.
        for name in ["again.odt", "again.docx", "again.md"] {
            stored(&mut s, name);
            let again = at(&format!("ram:b/{name}"));
            assert!(seen(&again)[..2] == wanted && seen(&again).len() == 3, "{from} into {to} as {name}: {:?}", shown(&again.editor.document));
            assert!(seen(&s)[..2] == wanted);
        }
    } }
}

#[test]
fn a_markdown_text_has_its_pictures_beside_it() {
    let (one, _) = two();
    let mut s = at("ram:a/one.odt");
    assert_eq!(stored(&mut s, "ram:c/my text.md"), 1);
    let text = String::from_utf8(on_disk("ram:c/my text.md", 1 << 20).unwrap()).unwrap();
    assert_eq!(text, "Look: ![it](my-text-pictures/p.png) and [there](../a/o.md) and [here](#x).\n");
    assert!(on_disk("ram:c/my-text-pictures/p.png", 1 << 20) == Some(one.clone()) && s.status().ends_with(&format!("FILE=ram:c/my text.md SAID=Saved {} bytes, 1 picture in my-text-pictures", text.len())), "{}", s.status());
    // It is that file's now, and is not written again.
    typed(&mut s, "x");
    assert!(seen(&s) == [Some(one.clone())]);
    let there = names();
    assert_eq!((stored(&mut s, "my text.md"), names()), (0, there));
    let (kept, _) = crate::packed::unpack(&crate::packed::pack(&s.editor.document, s.editor.cursor())).unwrap();
    assert_eq!(shown(&kept), ["my-text-pictures/p.png"]);
    // One that was taken away is written again, and one of another content is left as it is.
    puts("ram:c/my-text-pictures/p.png", b"\x89PNG\r\n\x1a\nanother one");
    let mut other = at("ram:a/one.docx");
    assert_eq!(stored(&mut other, "ram:c/my text.md"), 1);
    assert!(String::from_utf8(on_disk("ram:c/my text.md", 1 << 20).unwrap()).unwrap().contains("(my-text-pictures/p-2.png)") && on_disk("ram:c/my-text-pictures/p-2.png", 1 << 20) == Some(one.clone()));
    // What nobody knows as a picture has no file, which is told before.
    puts("ram:a/odd.odt", &with(&on_disk("ram:a/one.odt", 1 << 20).unwrap(), "Pictures/p.png", &|_| "no picture".into()));
    let mut odd = at("ram:a/odd.odt");
    assert_eq!(named(&mut odd, "odd.md"), Outcome::Redraw);
    has(&mut odd, "pictures that are inside of the document");
    assert!(matches!(press(&mut odd, KEY_ENTER), Outcome::Save { .. }) && odd.beside().count() == 0 && String::from_utf8_lossy(odd.bytes()).contains("\nLook: ![it](Pictures/p.png){width=6%} and "));
    // The same again: it is there already.
    let mut other = at("ram:a/one.docx");
    assert_eq!(stored(&mut other, "ram:c/my text.md"), 0);
    // A text saved in another directory leads to its pictures from there, and one beside it as before.
    let mut s = at("ram:a/one.md");
    assert_eq!(stored(&mut s, "ram:a/deep/er/x.md"), 0);
    assert!(on_disk("ram:a/deep/er/x.md", 1 << 20).unwrap().starts_with(b"Look: ![it](../../p.png) and "));
    assert!(seen(&s) == [Some(one.clone())]);
    assert_eq!(stored(&mut s, "ram:a/y.md"), 0);
    assert!(on_disk("ram:a/y.md", 1 << 20).unwrap().starts_with(b"Look: ![it](p.png) and ") && seen(&s) == [Some(one.clone())]);
    stored(&mut s, "ram:b/z.html");
    assert!(String::from_utf8(on_disk("ram:b/z.html", 1 << 20).unwrap()).unwrap().contains("<img src=\"../a/p.png\""));
    // What is copied from a text that was saved elsewhere leads to them too.
    copied(&mut s);
    stored(&mut s, "ram:a/deep/er/x.md");
    copied(&mut s);
    turned_to(&mut s, "ram:b/two.md");
    pasted(&mut s);
    assert_eq!(shown(&s.editor.document), ["p.png", "../a/p.png"]);
    let mut s = at("ram:a/one.md");
    // Put into an .odt file and out of it again: the file beside is the same.
    assert_eq!((stored(&mut s, "ram:a/w.odt"), stored(&mut s, "ram:a/w.md")), (0, 0));
    assert!(on_disk("ram:a/w.md", 1 << 20).unwrap().starts_with(b"Look: ![it](p.png) and "));
    // One of its name in the other directory is not it.
    assert_eq!((stored(&mut s, "ram:b/w.odt"), stored(&mut s, "ram:b/w.md")), (0, 1));
    assert!(on_disk("ram:b/w.md", 1 << 20).unwrap().starts_with(b"Look: ![it](w-pictures/p.png) and ") && on_disk("ram:b/w-pictures/p.png", 1 << 20) == Some(one.clone()));
    // Given up when it was asked about, its pictures are not written with the next file.
    let both = files::written(&crate::blocks::read("![a](p.png) and ![b](q.png)\n").unwrap(), Format::Odt, None, &|from, most| { let bytes = if from == "p.png" { CAT.to_vec() } else { photo(1) }; Some(bytes[..bytes.len().min(most)].to_vec()) }, NOWHERE).unwrap().bytes;
    let odd = Files::open(&both, 1 << 26, "").unwrap().archive.entries().map(|entry| entry.name.to_string()).find(|name| name.starts_with("Pictures/q")).unwrap();
    puts("ram:a/both.odt", &with(&both, &odd, &|_| "no picture".into()));
    let mut s = at("ram:a/both.odt");
    named(&mut s, "ram:b/v.md");
    assert!(s.status().contains("DIALOG=LEFT") && s.beside().count() == 1, "{}", s.status());
    press(&mut s, mind::abi::KEY_ESC);
    named(&mut s, "ram:b/v.html");
    assert_eq!(s.beside().count(), 0);
}

/// A web page is opened, and what is made of it is a document of its own (258-APP-0353).
#[test]
fn a_page_becomes_a_document() {
    // What it takes for the text's width is that of its pages.
    assert!((crate::paper::Paper::default().text() - crate::pages::Sheet::default().wide() as f32 / 1024.0 / 72.0).abs() < 0.001);
    let data = mime::base64_encode(CAT);
    let page = format!("<!DOCTYPE html><html><head><title>t</title></head><body><h1>Кот</h1><p>One <img src=\"p.png\" width=\"312\"> two <img src=\"data:image/png;base64,{data}\" alt=\"it\"> <a href=\"b.htm#x\">b</a><form><button>c</button></form></body></html>");
    puts("ram:w/p.png", CAT);
    puts("ram:w/page.html", page.as_bytes());
    puts("ram:w/b.htm", b"<title>b</title><p>B");
    let mut s = at("ram:w/page.html");
    assert!(s.status().ends_with("FILE=ram:w/page.html SAID=A web page, which stays as it is: F4 saves a document. Not in it: controls of forms"), "{}", s.status());
    assert_eq!((shown(&s.editor.document), widths(&s.editor.document), seen(&s)), (vec!["p.png".to_string(), "picture-1.png".into()], vec![50, 0], vec![Some(CAT.to_vec()), Some(CAT.to_vec())]));
    assert!(!s.editor.modified());
    // F4 asks for a name of its own, though nothing was typed.
    assert_eq!(press(&mut s, f(4)), Outcome::Redraw);
    has(&mut s, "ram:w/page.md");
    assert!(s.status().contains("DIALOG=SAVEAS"), "{}", s.status());
    press(&mut s, KEY_ESC);
    // A copy as a web page may go over it once that is said, and the document is still the page.
    puts("ram:w/copy.html", page.as_bytes());
    let mut c = at("ram:w/copy.html");
    assert_eq!(named(&mut c, "ram:w/copy.html"), Outcome::Save { path: "ram:w/copy.html".into(), sure: false });
    let was = names();
    assert_eq!(stored(&mut s, "ram:w/page.md"), 1);
    assert_eq!(names().into_iter().filter(|name| !was.contains(name)).collect::<Vec<_>>(), ["ram:w/page-pictures/picture-1.png", "ram:w/page.md"]);
    assert_eq!(on_disk("ram:w/page.html", 1 << 20).unwrap(), page.as_bytes());
    assert_eq!(String::from_utf8(on_disk("ram:w/page.md", 1 << 20).unwrap()).unwrap(), "---\nwrite: 2\n---\n\n# Кот\n\nOne ![](p.png){width=50%} two ![it](page-pictures/picture-1.png) [b](b.htm#x)\n");
    // It is a text like any other from now on.
    typed(&mut s, "x");
    assert!(matches!(press(&mut s, f(4)), Outcome::Save { path, .. } if path == "ram:w/page.md"), "{}", s.status());
    s.saved(Ok(1));
    // Into another kind of file its pictures go along.
    let mut s = at("ram:w/page.html");
    assert_eq!(stored(&mut s, "ram:w/page.odt"), 0);
    assert_eq!(parts(&on_disk("ram:w/page.odt", 1 << 20).unwrap()).len(), 2);
    assert_eq!(seen(&at("ram:w/page.odt")), [Some(CAT.to_vec()), Some(CAT.to_vec())]);
    // What is typed into it and not saved comes back over the page.
    let mut s = at("ram:w/page.html");
    typed(&mut s, "new ");
    let (kept, _) = crate::packed::unpack(&crate::packed::pack(&s.editor.document, s.editor.cursor())).unwrap();
    assert!(kept.same(&s.editor.document));
    // One that is told by its bytes alone has a file that stays as well.
    puts("ram:w/none", page.as_bytes());
    let mut s = at("ram:w/none");
    assert!(s.editor.document.source.page && press(&mut s, f(4)) == Outcome::Redraw);
    has(&mut s, "ram:w/none.md");
    press(&mut s, KEY_ESC);
    // A page that a link leads to is opened here.
    s.editor.go(Place { paragraph: 1, at: s.editor.document.paragraphs[1].text().len() - 1 }, false);
    assert_eq!(press(&mut s, f(11)), Outcome::Open("ram:w/b.htm".into()));
}

#[test]
fn addresses_lead_from_elsewhere() {
    for (address, was, dir, there) in [("p.png", "a", "a", "p.png"), ("p.png", "a", "b", "../a/p.png"), ("x/p.png", "a", "", "a/x/p.png"), ("../p.png", "a/b", "a", "p.png"), ("p.png", "", "a/b", "../../p.png"), ("p.png", "ram:a", "ram:a/b", "../p.png"),
        ("p.png", "ram:a", "data", "ram:a/p.png"), ("p.png", "ram:", "ram:a", "../p.png"), ("x/p.png", "data", "ram:a", "/data/x/p.png"), ("/x/p.png", "a", "b", "/x/p.png"), ("ram:p.png", "a", "b", "ram:p.png"), ("https://e.org/p.png", "a", "b", "https://e.org/p.png"), ("#x", "a", "b", "#x"), ("", "a", "b", "")] {
        assert_eq!(pictures::led(address, was, dir), there, "{address} from {was} to {dir}");
    }
}

/// The widths of the pictures, in the order they are shown.
pub fn widths(document: &Document) -> Vec<u8> { document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter_map(|run| match document.get(run.look.object) { Some(Thing::Image { width, .. }) => Some(*width), _ => None }).collect() }
/// What the files say of how wide and how high their pictures are, in thousandths of an inch.
fn sides(file: &[u8]) -> Vec<(u32, u32)> {
    let (name, tag, wide, high) = if Files::open(file, 1 << 26, "").unwrap().has("content.xml") { ("content.xml", "<draw:frame", " svg:width=\"", " svg:height=\"") } else { ("word/document.xml", "<wp:extent", " cx=\"", " cy=\"") };
    let xml = words(file, name);
    let side = |tag: &str, name: &str| { let from = tag.find(name).map_or(0, |at| at + name.len()); let text = tag[from..].split('"').next().unwrap(); (text.strip_suffix("in").map_or_else(|| text.parse::<f64>().unwrap_or(0.0) / 914_400.0, |inches| inches.parse().unwrap()) * 1000.0).round() as u32 };
    xml.match_indices(tag).map(|(at, _)| { let tag = &xml[at..at + xml[at..].find('>').unwrap()]; (side(tag, wide), side(tag, high)) }).collect()
}

/// The picture has 40 by 24 dots; the text of our own files is 6.496 inches wide.
#[test]
fn pictures_are_as_large_as_the_file_says() {
    let mut s = begun("One ![a](p.png) two.\n");
    let odt = saved(&mut s, "a.odt");
    let docx = saved(&mut s, "a.docx");
    assert!(sides(&odt) == [(417, 250)] && sides(&docx) == [(417, 250)], "{:?} {:?}", sides(&odt), sides(&docx));
    assert!(widths(&opened(&odt, "ram:a.odt").editor.document) == [0] && widths(&opened(&docx, "ram:a.docx").editor.document) == [0]);
    let extent = "cx=\"381000\" cy=\"228600\"";
    assert_eq!(words(&docx, "word/document.xml").matches(extent).count(), 2);
    let odt_of = |sides: &str| with(&odt, "content.xml", &|text| { assert!(text.contains("svg:width=\"0.4167in\" svg:height=\"0.2500in\"")); text.replace("svg:width=\"0.4167in\" svg:height=\"0.2500in\"", sides) });
    let docx_of = |cx: u32, cy: u32| with(&docx, "word/document.xml", &|text| text.replace(extent, &format!("cx=\"{cx}\" cy=\"{cy}\"")));
    let shape = "<w:pict><v:shape id=\"x\" style='position:absolute;width:144pt;height:1in;z-index:1' alt=\"a\"><v:imagedata r:id=\"ID\"/></v:shape></w:pict>";
    let old = with(&docx, "word/document.xml", &|text| {
        let (from, to) = (text.find("<w:drawing>").unwrap(), text.find("</w:drawing>").unwrap() + 12);
        let id = text[from..to].split("r:embed=\"").nth(1).unwrap().split('"').next().unwrap();
        format!("{}{}{}", text[..from].replacen("<w:document ", "<w:document xmlns:v=\"urn:schemas-microsoft-com:vml\" ", 1), shape.replace("ID", id), &text[to..])
    });
    // What the file says, and what the document has for it. The part of its own is 6 in both.
    for (file, name, width) in [(odt_of("svg:width=\"5cm\" svg:height=\"4cm\""), "a.odt", 30), (odt_of("svg:width=\"0.43in\" svg:height=\"1cm\""), "a.odt", 0), (odt_of("svg:width=\"90cm\" svg:height=\"9cm\""), "a.odt", 100), (odt_of("svg:width=\"1pt\" svg:height=\"1pt\""), "a.odt", 1),
        (odt_of("svg:width=\"5cm\" style:rel-width=\"6%\""), "a.odt", 6), (odt_of("svg:width=\"5cm\" style:rel-width=\"scale\""), "a.odt", 30), (odt_of(""), "a.odt", 0),
        (docx_of(1_800_000, 1_440_000), "a.docx", 30), (docx_of(390_000, 9525), "a.docx", 0), (docx_of(90_000_000, 9525), "a.docx", 100), (docx_of(0, 0), "a.docx", 0), (old.clone(), "a.docx", 31)] {
        let mut s = opened(&file, &format!("ram:{name}"));
        assert_eq!(widths(&s.editor.document), [width], "{name}");
        // Another word leaves the picture as it was.
        let inside = if name == "a.odt" { "content.xml" } else { "word/document.xml" };
        s.key(key(KEY_END, MOD_CTRL));
        typed(&mut s, " more");
        let more = again(&mut s);
        let of = |file: &[u8]| { let text = words(file, inside); let from = ["<draw:frame", "<w:drawing", "<w:pict"].iter().find_map(|tag| text.find(tag)).unwrap(); let to = ["</draw:frame>", "</w:drawing>", "</w:pict>"].iter().find_map(|tag| text.find(tag)).unwrap(); text[from..to].to_string() };
        assert_eq!(of(&more), of(&file));
        assert_eq!(widths(&opened(&more, &format!("ram:{name}")).editor.document), [width]);
        // The other kind of file has it as large, and so has a Markdown text.
        let mut s = opened(&file, &format!("ram:{name}"));
        let other = saved(&mut s, if name == "a.odt" { "b.docx" } else { "b.odt" });
        // A part that is as large as the picture's own size is nothing that a .docx file can say apart.
        assert_eq!(widths(&opened(&other, "ram:b").editor.document), [if width == 6 { 0 } else { width }], "{name}: {:?}", sides(&other));
        let mut s = opened(&file, &format!("ram:{name}"));
        let text = String::from_utf8(saved(&mut s, "b.md")).unwrap();
        assert!(if width > 0 { text.contains(&format!("width={width}%")) } else { !text.contains("width=") }, "{text}");
    }
    // Other words leave its size, and another width leaves the relation of its sides as the file has it.
    let changed = |file: &[u8], name: &str, words: &str, width: u8| {
        let mut s = opened(file, &format!("ram:{name}"));
        let from = shown(&s.editor.document)[0].clone();
        s.key(key(KEY_HOME, MOD_CTRL));
        for _ in 0..4 { s.key(key(KEY_RIGHT, 0)); }
        let (site, pose) = (stands(&s.editor.document)[0], poses(&s.editor.document)[0]);
        s.editor.set_image(Thing::Image { from, words: words.into(), title: String::new(), width, site, pose }).unwrap();
        assert_eq!(widths(&s.editor.document), [width]);
        let file = again(&mut s);
        assert_eq!(widths(&opened(&file, &format!("ram:{name}")).editor.document), [width], "{name} {width}: {:?}", sides(&file));
        file
    };
    let (one, two) = (odt_of("svg:width=\"5cm\" svg:height=\"4cm\""), docx_of(1_800_000, 1_440_000));
    assert!(words(&changed(&one, "a.odt", "b", 30), "content.xml").contains("svg:width=\"5cm\" svg:height=\"4cm\"><draw:image"));
    assert!(words(&changed(&two, "a.docx", "b", 30), "word/document.xml").contains("cx=\"1800000\" cy=\"1440000\""));
    assert_eq!(sides(&changed(&one, "a.odt", "a", 50)), [(3248, 2598)]);
    assert_eq!(sides(&changed(&two, "a.docx", "a", 50)), [(3248, 2598)]);
    // As large as its dots say again.
    assert_eq!(sides(&changed(&one, "a.odt", "a", 0)), [(417, 333)]);
    assert_eq!(sides(&changed(&two, "a.docx", "a", 0)), [(417, 333)]);
    let half = words(&changed(&old, "a.docx", "a", 50), "word/document.xml");
    assert!(half.contains("style=\"position:absolute;z-index:1;width:233.86pt;height:116.93pt\""), "{half}");
    // One picture in three widths is three of them.
    let mut s = begun("---\nwrite: 2\n---\n\n![a](p.png) ![a](p.png){width=20%} ![a](p.png){width=70%} ![a](p.png){width=20%}\n");
    for name in ["c.odt", "c.docx", "d.odt"] {
        let file = saved(&mut s, name);
        assert_eq!((widths(&s.editor.document), widths(&opened(&file, &format!("ram:{name}")).editor.document), parts(&file).len()), (vec![0, 20, 70, 20], vec![0, 20, 70, 20], 1), "{name}");
        s = opened(&file, &format!("ram:{name}"));
    }
}

/// Of another text's width a picture takes the same part, and one of its own size stays so (258-APP-0354).
#[test]
fn a_picture_goes_with_its_text() {
    let mut s = begun("---\nwrite: 2\n---\n\n![a](p.png) ![a](p.png){width=50%}\n\nTwo\n");
    for name in ["a.odt", "a.docx"] {
        let was = saved(&mut s, name);
        assert_eq!(sides(&was), [(417, 250), (3248, 1949)], "{name}");
        // 100 mm of text, then what it was.
        let mut o = opened(&was, &format!("ram:{name}"));
        let old = o.editor.document.paper;
        let new = crate::paper::Paper { margins: [200, 550, 200, 550], ..old };
        let turned = |o: &mut Screen, to: crate::paper::Paper| o.editor.papered(to, crate::sheets::For::All).unwrap();
        turned(&mut o, new);
        let now = again(&mut o);
        assert_eq!(sides(&now), [(417, 250), (1969, 1181)], "{name}");
        let mut o = opened(&now, &format!("ram:{name}"));
        assert_eq!((widths(&o.editor.document), o.editor.document.paper), (vec![0, 50], new), "{name}");
        turned(&mut o, old);
        assert_eq!(sides(&again(&mut o)), sides(&was), "{name}");
    }
}

/// A file of another name says what went into it, the same one only what it had not yet.
#[test]
fn each_file_says_what_went_into_it() {
    let mut s = begun("One ![a](p.png) and ![b](photo.jpeg).\n");
    for name in ["a.docx", "a.odt", "b.docx", "b.odt", "c.odt"] {
        let file = saved(&mut s, name);
        assert!(s.status().ends_with(&format!("FILE=ram:{name} SAID=Saved {} bytes, 2 pictures put in it", file.len())) && parts(&file).len() == 2, "{}", s.status());
        let file = again(&mut s);
        assert!(s.status().ends_with(&format!("SAID=Saved {} bytes", file.len())) && parts(&file).len() == 2, "{}", s.status());
    }
}

/// Any document goes from file to file with its pictures, and each of the files is what it is without them otherwise.
#[test]
fn any_document_takes_its_pictures_along() {
    GONE.with(|gone| gone.set(false));
    let load: &dyn Fn(&str, usize) -> Option<Vec<u8>> = &|from, most| beside(&format!("ram:{from}"), most);
    for seed in 1..=super::random::rounds(200) {
        let mut document = super::random::any(seed);
        document.source = Default::default();
        for (step, format) in [Format::Odt, Format::Docx, Format::Odt, Format::Markdown].into_iter().enumerate() {
            let count = shown(&document).len();
            let written = files::written(&document, format, None, if step == 0 { load } else { &|_, _| None }, NOWHERE).unwrap();
            let links = files::written(&document, format, None, &|_, _| None, NOWHERE).unwrap();
            assert!(written.lost == links.lost && written.outside == 0, "seed {seed} step {step}: {:?} {:?}", written.lost, links.lost);
            let gone = written.left.iter().find(|(what, _)| what == "pictures that are inside of the document").map_or(0, |(_, count)| *count);
            assert_eq!(gone, if format == Format::Markdown { count } else { 0 }, "seed {seed} step {step}");
            if format == Format::Markdown { break; }
            let package = written.bytes;
            document = files::read(&package).unwrap().0;
            document.source.package = package;
            let there = shown(&document);
            // A page without a head of its own gets that of all in a file that needs it.
            assert!(step > 0 || there.len() <= count || ends::Ends::new(&document).any(), "seed {seed}");
            assert!(there.iter().all(|from| document.source.picture(from, usize::MAX).as_deref() == Some(CAT)), "seed {seed} step {step}: {there:?}");
        }
    }
}

/// Writes `MIND_FILE` as `.odt` and `.docx` with what is beside it into `MIND_TO`.
#[test]
#[ignore]
fn put_in() {
    let (path, to) = (std::env::var("MIND_FILE").unwrap(), std::env::var("MIND_TO").unwrap());
    let bytes = std::fs::read(&path).unwrap();
    let (mut document, _) = files::read(&bytes).unwrap();
    if document.source.format != Format::Markdown { document.source.package = bytes; }
    let dir = std::path::Path::new(&path).parent().unwrap();
    let name = std::path::Path::new(&path).file_stem().unwrap().to_str().unwrap();
    for format in [Format::Odt, Format::Docx] {
        let begun = std::time::Instant::now();
        let written = files::written(&document, format, Some(((2026, 12, 26), 3600)), &|from, most| { let mut bytes = std::fs::read(dir.join(from.replace("%20", " "))).ok()?; bytes.truncate(most); Some(bytes) }, NOWHERE).unwrap();
        println!("{name}{}: {} bytes, {} pictures, {} outside, left {:?}, lost {:?}, {:?}", files::end(format), written.bytes.len(), written.album.len(), written.outside, written.left, written.lost, begun.elapsed());
        std::fs::write(format!("{to}/{name}{}", files::end(format)), written.bytes).unwrap();
    }
}

/// MIND_FILES, MIND_TO: each file that shows pictures of its own as one of the other kind and as Markdown, and those read again.
#[test]
#[ignore]
fn files_go_over() {
    let (mut all, mut shown_in_all, mut gone, mut sized, mut other) = (0, 0, 0, 0, 0);
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let bytes = std::fs::read(path).unwrap();
        let Ok((mut document, _)) = files::read(&bytes) else { continue };
        document.source.package = bytes;
        let of = |document: &Document| shown(document).iter().filter_map(|from| document.source.picture(from, usize::MAX)).collect::<Vec<_>>();
        let there = of(&document);
        if there.is_empty() { continue; }
        let to = if document.source.format == Format::Odt { Format::Docx } else { Format::Odt };
        let written = match files::written(&document, to, None, &|_, _| None, NOWHERE) { Ok(written) => written, Err(why) => { println!("{path}: {why}"); continue } };
        let mut again = files::read(&written.bytes).unwrap().0;
        again.source.package = written.bytes.clone();
        let here = of(&again);
        let lost = written.left.iter().find(|(what, _)| what.starts_with("pictures that")).map_or(0, |(_, count)| *count);
        // As large as they were; one that is about as large as its dots say may count as that in the other file.
        let (wide, now) = (widths(&document), widths(&again));
        if wide.len() == now.len() {
            sized += wide.iter().filter(|wide| **wide > 0).count();
            let far = wide.iter().zip(&now).filter(|(wide, now)| wide != now && **now > 0 && **wide > 0).count();
            other += wide.iter().zip(&now).filter(|(wide, now)| wide != now).count();
            if far > 0 { println!("{path}: {far} of another width: {wide:?} {now:?}"); }
        }
        // Those it cannot have are told of, and the others are the same in the same order.
        let mut left = there.iter();
        let same = here.iter().all(|one| left.any(|other| other == one));
        (all, shown_in_all, gone) = (all + 1, shown_in_all + there.len(), gone + lost);
        if !same || here.len() + lost != there.len() || written.lost.is_some() { println!("{path}: {} pictures, {} there, {lost} told of, lost {:?}", there.len(), here.len(), written.lost); }
        if let Ok(dir) = std::env::var("MIND_TO") { std::fs::write(format!("{dir}/{nth:05}{}", files::end(to)), &written.bytes).unwrap(); }
        let name = format!("{nth:05}.md");
        let text = files::marked(&document, pictures::Pictures::beside(&document, &name, (path, document.source.format), &|_, _| None));
        let again = files::read(&text.bytes).unwrap().0;
        assert_eq!(widths(&again), wide, "{path}");
        let here: Vec<&[u8]> = shown(&again).iter().filter_map(|from| text.beside.iter().find(|part| part.name == *from).map(|part| part.bytes.as_slice())).collect();
        let lost = text.left.iter().find(|(what, _)| what.starts_with("pictures that")).map_or(0, |(_, count)| *count);
        let mut left = there.iter();
        if !here.iter().all(|one| left.any(|other| other == one)) || lost > 0 || here.len() != there.len() { println!("{path} as Markdown: {} pictures, {} there, {lost} files told of", there.len(), here.len()); }
        if let Ok(dir) = std::env::var("MIND_TO") {
            std::fs::write(format!("{dir}/{name}"), &text.bytes).unwrap();
            for part in &text.beside { let path = format!("{dir}/{}", part.name); std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap(); std::fs::write(path, part.bytes.as_slice()).unwrap(); }
        }
    }
    println!("{all} files with {shown_in_all} pictures, {gone} of them not there and told of; {sized} of a width of their own, {other} between that and none");
}

/// A part whose name has a space is the same one after its paragraph was changed (258-APP-0354).
#[test]
fn a_name_with_a_space_stays() {
    for (name, inside) in [("a.odt", "content.xml"), ("a.docx", "word/_rels/document.xml.rels")] {
        let made = saved(&mut begun("One ![a](p.png) two.\n"), name);
        let was = parts(&made)[0].clone();
        let spaced = was.replace(".png", " 1.png");
        let files = Files::open(&made, 1 << 26, "").unwrap();
        let mut out = crate::deflate::Archive::new(None);
        for entry in files.archive.entries() {
            let mut bytes = files.read(entry.name).unwrap().unwrap();
            if entry.name == inside || entry.name.ends_with("manifest.xml") { bytes = String::from_utf8(bytes).unwrap().replace(".png\"", " 1.png\"").into_bytes(); }
            out.file(if entry.name == was { &spaced } else { entry.name }, entry.name != "mimetype");
            out.write(&bytes);
        }
        let mut s = opened(&out.finish(), &format!("ram:{name}"));
        let from = shown(&s.editor.document);
        assert!(from[0].ends_with(" 1.png") && s.editor.document.source.picture(&from[0], 9).is_some(), "{from:?}");
        // Another word, and another width, for which the frame is made anew.
        for step in 0..2 {
            s.key(key(KEY_HOME, MOD_CTRL));
            if step == 0 { typed(&mut s, "Some "); } else { for _ in 0..9 { s.key(key(KEY_RIGHT, 0)); } s.editor.set_image(Thing::Image { from: from[0].clone(), words: "b".into(), title: String::new(), width: 40, site: None, pose: Default::default() }).unwrap(); }
            let file = again(&mut s);
            let other = opened(&file, &format!("ram:{name}")).editor.document;
            assert_eq!((shown(&other), parts(&file)), (from.clone(), vec![spaced.clone()]), "{name} {step}");
        }
    }
}

/// Where the pictures of a document stand, in their order.
/// How they are shown.
pub fn poses(document: &Document) -> Vec<crate::pose::Pose> { document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter_map(|run| match document.get(run.look.object) { Some(Thing::Image { pose, .. }) => Some(*pose), _ => None }).collect() }
pub fn stands(document: &Document) -> Vec<Option<Site>> { document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter_map(|run| match document.get(run.look.object) { Some(Thing::Image { site, .. }) => Some(*site), _ => None }).collect() }
fn put(across: Across, wrap: Wrap) -> Option<Site> { Some(Site { across, down: Down::Lower(0), wrap }) }

/// Where a picture stands is told by what the file says of it (258-APP-0371, 000-APP-0381). The text is 165 mm wide and begins 25 from the
/// sheet's edge, the picture is 1.949 inches wide.
#[test]
fn files_have_pictures_anywhere() {
    let mut s = begun("---\nwrite: 2\n---\n\nOne ![a](p.png){width=30%} two.\n");
    let (odt, docx) = (saved(&mut s, "a.odt"), saved(&mut s, "a.docx"));
    let (left, right, own) = (Some(Site::LEFT), Some(Site::RIGHT), None);
    let read = |file: &[u8]| stands(&files::read(file).unwrap().0);
    assert_eq!((read(&odt), read(&docx)), (vec![own], vec![own]));
    // What is around the picture's own part in the newer way of drawing.
    let placed = |place: &str, wrap: &str| with(&docx, "word/document.xml", &|text| {
        let (from, to) = (text.find("<wp:inline").unwrap(), text.find("</wp:inline>").unwrap());
        let inside = &text[text[from..].find('>').unwrap() + from + 1..to];
        let (extent, rest) = inside.split_at(inside.find("<wp:docPr").unwrap());
        let behind = u8::from(wrap.contains("behind"));
        format!("{}<wp:anchor behindDoc=\"{behind}\"><wp:simplePos x=\"0\" y=\"0\"/>{place}{extent}{}{rest}</wp:anchor>{}", &text[..from], wrap.replace("behind", "<wp:wrapNone/>"), &text[to + 12..])
    });
    let anchored = |place: &str, wrap: &str| placed(&format!("{place}<wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>99</wp:posOffset></wp:positionV>"), wrap);
    let far = |of: &str, inches: f32| format!("<wp:positionH relativeFrom=\"{of}\"><wp:posOffset>{}</wp:posOffset></wp:positionH>", (inches * 914_400.0) as i64);
    let align = |side: &str| format!("<wp:positionH relativeFrom=\"margin\"><wp:align>{side}</wp:align></wp:positionH>");
    let both = "<wp:wrapSquare wrapText=\"bothSides\"/>";
    for (place, wrap, stands) in [
        (far("column", 0.0), "<wp:wrapSquare wrapText=\"left\"/>", put(Across::Left, Wrap::Left)), (far("column", 4.0), "<wp:wrapSquare wrapText=\"right\"/>", put(Across::At(1016), Wrap::Right)),
        (align("right"), both, right), (align("left"), both, left), (align("center"), both, put(Across::Middle, Wrap::Both)), (align("outside"), both, right), (align("right"), "<wp:wrapTight wrapText=\"bothSides\"><wp:wrapPolygon edited=\"0\"/></wp:wrapTight>", right),
        (align("right"), "<wp:wrapThrough wrapText=\"largest\"/>", put(Across::Right, Wrap::Left)), (far("column", 0.5), "<wp:wrapSquare wrapText=\"largest\"/>", put(Across::At(127), Wrap::Right)), (far("column", 4.0), "<wp:wrapSquare wrapText=\"largest\"/>", put(Across::At(1016), Wrap::Left)),
        (far("column", 0.5), both, put(Across::At(127), Wrap::Both)), (far("margin", -0.4), both, put(Across::At(-102), Wrap::Both)), (far("page", 1.0), both, put(Across::At(4), Wrap::Both)), (far("page", 5.0), both, put(Across::At(1020), Wrap::Both)),
        (far("rightMargin", -2.0), both, put(Across::At(1142), Wrap::Both)), (far("leftMargin", 0.2), both, put(Across::At(-199), Wrap::Both)),
        ("<wp:positionH relativeFrom=\"page\"><wp:align>right</wp:align></wp:positionH>".into(), both, put(Across::At(1850 - 495), Wrap::Both)), ("<wp:positionH relativeFrom=\"page\"><wp:align>center</wp:align></wp:positionH>".into(), both, put(Across::At(552), Wrap::Both)),
        // Where hundredths are told, the length stands in a place of its own after them.
        (format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice Requires=\"wp14\"><wp:positionH relativeFrom=\"column\"><wp14:pctPosHOffset xmlns:wp14=\"x\">9000</wp14:pctPosHOffset></wp:positionH></mc:Choice><mc:Fallback>{}</mc:Fallback></mc:AlternateContent>", far("column", 0.5)), both, put(Across::At(127), Wrap::Both)),
        // No words are beside these.
        (far("column", 4.0), "<wp:wrapTopAndBottom/>", put(Across::At(1016), Wrap::Apart)), (far("column", 4.0), "<wp:wrapNone/>", put(Across::At(1016), Wrap::Over)), (align("left"), "behind", put(Across::Left, Wrap::Behind)),
    ] { assert_eq!(read(&anchored(&place, wrap)), [stands], "{place} {wrap}"); }
    // How far down: the sheet is 297 mm high with 20 above and below the text, and the picture of 2 by 1 dots 24.8.
    for (place, down) in [
        ("paragraph\"><wp:posOffset>360000</wp:posOffset>", Down::Lower(100)), ("line\"><wp:posOffset>-360000</wp:posOffset>", Down::Lower(-100)), ("paragraph\"><wp:align>top</wp:align>", Down::Lower(0)), ("page\"><wp:posOffset>720000</wp:posOffset>", Down::Sheet(200)),
        ("margin\"><wp:posOffset>720000</wp:posOffset>", Down::Sheet(400)), ("margin\"><wp:align>top</wp:align>", Down::Sheet(200)), ("topMargin\"><wp:posOffset>720000</wp:posOffset>", Down::Sheet(200)), ("bottomMargin\"><wp:posOffset>0</wp:posOffset>", Down::Sheet(2770)),
        ("page\"><wp:align>top</wp:align>", Down::Sheet(0)),
    ] { assert_eq!(read(&placed(&format!("{}<wp:positionV relativeFrom=\"{place}</wp:positionV>", align("left")), both)), [Some(Site { down, ..Site::LEFT })], "{place}"); }
    let low = |of: &str, side: &str| match read(&placed(&format!("{}<wp:positionV relativeFrom=\"{of}\"><wp:align>{side}</wp:align></wp:positionV>", align("left")), both))[0] { Some(Site { down: Down::Sheet(low), .. }) => low, other => panic!("{other:?}") };
    let high = 2970 - low("page", "bottom");
    assert!((100..1000).contains(&high) && low("margin", "bottom") == 2770 - high && (low("page", "center") - (2970 - high) / 2).abs() <= 1, "{high}");
    // The older way of drawing.
    let old = |style: &str, wrap: &str| with(&docx, "word/document.xml", &|text| {
        let (from, to) = (text.find("<w:drawing>").unwrap(), text.find("</w:drawing>").unwrap() + 12);
        let id = text[from..to].split("r:embed=\"").nth(1).unwrap().split('"').next().unwrap();
        format!("{}<w:pict><v:shape id=\"x\" style='{style};width:144pt;height:72pt' alt=\"a\"><v:imagedata r:id=\"{id}\"/>{wrap}</v:shape></w:pict>{}", text[..from].replacen("<w:document ", "<w:document xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:w10=\"urn:schemas-microsoft-com:office:word\" ", 1), &text[to..])
    });
    let square = "<w10:wrap type=\"square\"/>";
    for (style, wrap, stands) in [("position:absolute;margin-left:0", square, left), ("position:absolute;margin-left:300pt;margin-top:0", square, put(Across::At(1058), Wrap::Both)), ("position:absolute;margin-left:3in", "<w10:wrap type=\"tight\" side=\"right\"/>", put(Across::At(762), Wrap::Right)), ("position:absolute;margin-left:0;mso-position-horizontal:right", square, right),
        ("position:absolute;margin-left:300pt", "<w10:wrap type=\"topAndBottom\"/>", put(Across::At(1058), Wrap::Apart)), ("position:absolute;margin-left:300pt", "", put(Across::At(1058), Wrap::Over)), ("position:absolute;margin-left:300pt;z-index:-5", "", put(Across::At(1058), Wrap::Behind)), ("margin-left:300pt", square, own),
        ("position:absolute;margin-left:0;margin-top:72pt", square, Some(Site { down: Down::Lower(254), ..Site::LEFT })), ("position:absolute;margin-left:0;margin-top:72pt;mso-position-vertical-relative:page", square, Some(Site { down: Down::Sheet(254), ..Site::LEFT })),
        ("position:absolute;margin-left:0;mso-position-horizontal:center;mso-position-horizontal-relative:page;mso-position-vertical:top;mso-position-vertical-relative:margin", square, Some(Site { across: Across::At(546), down: Down::Sheet(200), wrap: Wrap::Both }))] { assert_eq!(read(&old(style, wrap)), [stands], "{style} {wrap}"); }
    // A frame's style says it in an .odt file, or one that this is based on.
    let framed = |anchor: &str, more: &str, says: &str| with(&with(&odt, "styles.xml", &|text| { assert!(text.contains("</office:styles>")); text.replace("</office:styles>", &format!("<style:style style:name=\"F1\" style:family=\"graphic\"><style:graphic-properties {says}/></style:style></office:styles>")) }), "content.xml", &|text| {
        assert!(text.contains("<draw:frame text:anchor-type=\"as-char\"") && text.contains("<office:automatic-styles/>"), "{text}");
        text.replace("<draw:frame text:anchor-type=\"as-char\"", &format!("<draw:frame draw:style-name=\"F2\" text:anchor-type=\"{anchor}\"{more}")).replace(" style:rel-width=\"30%\" style:rel-height=\"scale\"", "")
            .replace("<office:automatic-styles/>", "<office:automatic-styles><style:style style:name=\"F2\" style:family=\"graphic\" style:parent-style-name=\"F1\"/></office:automatic-styles>")
    });
    for (anchor, more, says, stands) in [
        ("paragraph", "", "style:wrap=\"left\" style:horizontal-pos=\"left\"", put(Across::Left, Wrap::Left)), ("char", "", "style:wrap=\"right\" style:horizontal-pos=\"right\"", put(Across::Right, Wrap::Right)),
        ("char", "", "style:wrap=\"parallel\" style:horizontal-pos=\"right\"", right), ("char", "", "style:wrap=\"parallel\" style:horizontal-pos=\"left\"", left), ("char", "", "style:wrap=\"dynamic\" style:horizontal-pos=\"center\"", put(Across::Middle, Wrap::Both)),
        ("paragraph", " svg:x=\"4in\"", "style:wrap=\"parallel\" style:horizontal-pos=\"from-left\"", put(Across::At(1016), Wrap::Both)), ("paragraph", " svg:x=\"1in\"", "style:wrap=\"biggest\" style:horizontal-pos=\"from-left\"", put(Across::At(254), Wrap::Right)),
        ("paragraph", " svg:x=\"3.2in\"", "style:wrap=\"parallel\" style:horizontal-pos=\"from-left\" style:horizontal-rel=\"page\"", put(Across::At(563), Wrap::Both)), ("paragraph", " svg:x=\"3.2in\" svg:y=\"1in\"", "style:wrap=\"parallel\" style:horizontal-pos=\"left\" style:vertical-pos=\"from-top\" style:vertical-rel=\"page\"", Some(Site { down: Down::Sheet(254), ..Site::LEFT })),
        ("paragraph", " svg:y=\"1in\"", "style:wrap=\"parallel\" style:horizontal-pos=\"left\" style:vertical-pos=\"from-top\" style:vertical-rel=\"paragraph\"", Some(Site { down: Down::Lower(254), ..Site::LEFT })), ("paragraph", " svg:y=\"1in\"", "style:wrap=\"parallel\" style:horizontal-pos=\"left\" style:vertical-pos=\"from-top\" style:vertical-rel=\"page-content\"", Some(Site { down: Down::Sheet(454), ..Site::LEFT })),
        ("paragraph", "", "style:wrap=\"none\" style:horizontal-pos=\"right\"", put(Across::Right, Wrap::Apart)), ("char", "", "style:wrap=\"run-through\" style:horizontal-pos=\"right\"", put(Across::Right, Wrap::Over)), ("char", "", "style:wrap=\"run-through\" style:run-through=\"background\" style:horizontal-pos=\"right\"", put(Across::Right, Wrap::Behind)),
        ("as-char", "", "style:wrap=\"parallel\" style:horizontal-pos=\"right\"", own), ("page", "", "style:wrap=\"parallel\" style:horizontal-pos=\"right\"", own),
    ] { assert_eq!(read(&framed(anchor, more, says)), [stands], "{anchor} {more} {says}"); }
}

/// A picture put at an edge is there in the files and stays as wide; what was said of it otherwise stays, and one nobody moved is as the
/// file has it (258-APP-0371).
#[test]
fn a_picture_goes_to_an_edge_in_files() {
    let (left, right, own) = (Some(Site::LEFT), Some(Site::RIGHT), None);
    let anywhere = |across, down, wrap| Some(Site { across, down, wrap });
    let mut s = begun("---\nwrite: 2\n---\n\nOne ![a](p.png){width=30%} two ![b](p.png){width=30% align=right} three ![c](p.png){align=left}.\n");
    let mut s = { let odt = saved(&mut s, "a.odt"); let docx = saved(&mut opened(&odt, "ram:a.odt"), "b.docx"); let odt = saved(&mut opened(&docx, "ram:b.docx"), "c.odt"); assert_eq!(stands(&opened(&odt, "ram:c.odt").editor.document), [own, right, left]); opened(&odt, "ram:c.odt") };
    for name in ["d.odt", "d.docx"] {
        let mut file = saved(&mut s, name);
        let inside = if name == "d.odt" { "content.xml" } else { "word/document.xml" };
        let now = |file: &[u8]| { let document = opened(file, &format!("ram:{name}")).editor.document; (stands(&document), widths(&document)) };
        assert_eq!(now(&file), (vec![own, right, left], vec![30, 30, 0]), "{name}");
        // Another word leaves all that is said of them.
        let of = |file: &[u8]| { let (text, [from, to]) = (words(file, inside), if name == "d.odt" { ["<draw:frame", "</draw:frame>"] } else { ["<w:drawing", "</w:drawing>"] }); text.match_indices(from).map(|(at, _)| String::from(&text[at..at + text[at..].find(to).unwrap()])).collect::<Vec<_>>() };
        let mut o = opened(&file, &format!("ram:{name}"));
        o.key(key(KEY_END, MOD_CTRL));
        typed(&mut o, " more");
        assert_eq!(of(&again(&mut o)), of(&file));
        // The first one goes to an edge, to the other, anywhere, among the words again, and it is as wide as it was. The others stay.
        for to in [left, right, anywhere(Across::At(-150), Down::Sheet(333), Wrap::Behind), anywhere(Across::Middle, Down::Lower(-77), Wrap::Over), anywhere(Across::At(481), Down::Lower(120), Wrap::Both), anywhere(Across::At(481), Down::Lower(0), Wrap::Left), anywhere(Across::Left, Down::Sheet(1), Wrap::Right), anywhere(Across::Right, Down::Lower(1), Wrap::Apart), own] {
            let mut o = opened(&file, &format!("ram:{name}"));
            o.key(key(KEY_HOME, MOD_CTRL));
            for _ in 0..4 { o.key(key(KEY_RIGHT, 0)); }
            o.editor.set_image(Thing::Image { from: shown(&o.editor.document)[0].clone(), words: "a".into(), title: String::new(), width: 30, site: to, pose: Default::default() }).unwrap();
            let was = of(&file);
            file = again(&mut o);
            assert_eq!(now(&file), (vec![to, right, left], vec![30, 30, 0]), "{name} {to:?}");
            assert_eq!(of(&file)[1..], was[1..]);
        }
        s = opened(&file, &format!("ram:{name}"));
    }
}
