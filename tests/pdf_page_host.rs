//! Host tests of how `read` draws the pages of PDF files (266-APP-0329, 0330, 0333): outlines, letters, pictures, shadings, what is
//! seen through. Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/pdf_page_host.rs -o <out> && <out>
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

use pdf::draw::{page, Store};
use pdf::pages::Document;

/// A page drawn: its width and its dots, 0xRRGGBB.
struct Drawn { wide: usize, dots: Vec<u32>, lacking: Vec<String> }

impl Drawn {
    fn at(&self, x: usize, y: usize) -> u32 { self.dots[y * self.wide + x] }
}

fn draw(book: &Document, nth: usize, scale: f64) -> Drawn {
    let own = &book.pages[nth];
    let size = own.size();
    let (wide, high) = ((size.0 * scale).ceil() as i32, (size.1 * scale).ceil() as i32);
    let (layer, lacking) = page(&book.file, own, scale, [0, 0, wide, high], &mut Store::default(), &|| true);
    Drawn { wide: wide as usize, dots: layer.pixels.iter().map(|dot| { assert_eq!(dot >> 24, 255, "paper is seen through"); dot & 0xFF_FFFF }).collect(), lacking: lacking.iter().map(|one| one.to_string()).collect() }
}

fn apart(a: u32, b: u32) -> u32 { [16, 8, 0].iter().map(|n| (a >> n & 255).abs_diff(b >> n & 255)).max().unwrap() }

/// The pages of `pictures.pdf` hold pictures packed in every way there is; what each is of is told here once more.
#[test]
fn pictures_packed_each_way() {
    const WIDE: i64 = 96;
    const HIGH: i64 = 64;
    let rgb = |r: i64, g: i64, b: i64| (r << 16 | g << 8 | b) as u32;
    let black = |x: i64, y: i64| ((x * x + 3 * y * y) / 97 + x / 8) % 3 == 0;
    let gray = |x: i64, y: i64| (x * 2 + y) % 256;
    let colour = |x: i64, y: i64| [x * 255 / 95, y * 255 / 63, 255 - (x + y) * 255 / 158];
    // Runs of each length, first black ones on white, then white ones on black.
    let long: Vec<i64> = (0..65).chain((128..2624).step_by(64)).chain([2623]).collect();
    let on = |part: i64, own: i64| (own * part + 255 * (255 - part) + 127) / 255;
    let book = Document::open(std::fs::read("tests/data/read/pdf/pictures.pdf").unwrap(), b"").unwrap();
    let mut bad = Vec::new();
    for (nth, own) in book.pages.iter().enumerate() {
        let what = String::from_utf8_lossy(own.dict.get("What").text().unwrap()).into_owned();
        let of = String::from_utf8_lossy(own.dict.get("Of").name().unwrap()).into_owned();
        let near = own.dict.get("Near").whole().unwrap() as u32;
        let drawn = draw(&book, nth, 1.0);
        assert!(drawn.lacking.is_empty(), "{what}: {:?}", drawn.lacking);
        let want = |x: i64, y: i64| match of.as_str() {
            "Dots" => if black(x, y) { 0 } else { 0xFF_FFFF },
            "Runs" => if (x < long[y as usize / 2]) == (y % 2 == 1) { 0 } else { 0xFF_FFFF },
            "Colour" => { let [r, g, b] = colour(x, y); rgb(r, g, b) }
            "Gray" => { let n = gray(x, y); rgb(n, n, n) }
            // White paper under black ink, which is not quite black.
            "Ink" => { let k = gray(x, y); rgb(on(k, 35), on(k, 31), on(k, 32)) }
            "List" => { let n = gray(x, y) / 16; rgb(n * 17, n * 3, 255 - n * 17) }
            "Through" => { let [r, g, b] = colour(x, y).map(|n| on(gray(x, y), n)); rgb(r, g, b) }
            "Masked" => if black(x, y) { let [r, g, b] = colour(x, y); rgb(r, g, b) } else { 0xFF_FFFF },
            "Keyed" => { let n = gray(x, y); if (100..=180).contains(&n) { 0xFF_FFFF } else { rgb(n, n, n) } }
            "Half" => if y < HIGH / 2 { let [r, g, b] = colour(x, y); rgb(r, g, b) } else { 0xFF_FFFF },
            other => panic!("{other}"),
        };
        let size = if of == "Runs" { (2623, long.len() * 2) } else { (WIDE as usize, HIGH as usize) };
        assert_eq!((drawn.wide, drawn.dots.len() / drawn.wide), size, "{what}");
        let worst = (0..drawn.dots.len()).map(|i| (apart(drawn.dots[i], want((i % size.0) as i64, (i / size.0) as i64)), i)).max_by_key(|one| one.0).unwrap();
        let count = (0..drawn.dots.len()).filter(|&i| apart(drawn.dots[i], want((i % size.0) as i64, (i / size.0) as i64)) > near).count();
        if worst.0 > near { bad.push(format!("{what} ({of}): {count} dots, the worst {} at {}, {}: {:06x}", worst.0, worst.1 % size.0, worst.1 / size.0, drawn.dots[worst.1])); }
    }
    assert!(bad.is_empty(), "{bad:#?}");
    assert_eq!(book.pages.len(), 50);
}

// ---- Pages made here ----

/// A file with one page of 60 by 40 points: what it is drawn by, its resources, and more objects from number 5 on.
fn sheet(drawn: &str, resources: &str, more: &[&[u8]]) -> Document { sheet_of(drawn, resources, "/MediaBox [0 0 60 40]", more) }

fn sheet_of(drawn: &str, resources: &str, page: &str, more: &[&[u8]]) -> Document {
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [90 0 R 91 0 R] /D << /OFF [91 0 R] >> >> >>".to_vec(), b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << {resources} >> {page} >>").into_bytes(), stream("", drawn.as_bytes()),
    ];
    objects.extend(more.iter().map(|one| one.to_vec()));
    let (mut out, mut places) = (b"%PDF-1.7\n".to_vec(), Vec::new());
    for (i, object) in objects.iter().enumerate() { places.push(out.len()); out.extend(format!("{} 0 obj\n", i + 1).bytes()); out.extend(object); out.extend(b"\nendobj\n"); }
    let table = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for place in places { out.extend(format!("{place:010} 00000 n \n").bytes()); }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", objects.len() + 1).bytes());
    Document::open(out, b"").unwrap()
}

fn stream(said: &str, data: &[u8]) -> Vec<u8> { [format!("<< {said} /Length {} >>\nstream\n", data.len()).as_bytes(), data, b"\nendstream"].concat() }

const PAPER: u32 = 0xFF_FFFF;

/// The rows of a page with a letter for each dot: `#` black, `.` paper, `+` between, or as `named` says.
fn rows(drawn: &Drawn, named: &[(u32, char)]) -> Vec<String> {
    drawn.dots.chunks(drawn.wide).map(|row| row.iter().map(|&dot| named.iter().find(|one| one.0 == dot).map_or(match dot { 0 => '#', PAPER => '.', _ => '+' }, |one| one.1)).collect()).collect()
}

/// Whether a box of dots, from the left and the top, is all of one colour.
fn all(drawn: &Drawn, [a, b, c, d]: [usize; 4], colour: u32) -> bool { (b..d).all(|y| (a..c).all(|x| apart(drawn.at(x, y), colour) <= 1)) }

fn look(drawn: &str, resources: &str, more: &[&[u8]]) -> Drawn { let drawn = draw(&sheet(drawn, resources, more), 0, 1.0); assert!(drawn.lacking.is_empty(), "{:?}", drawn.lacking); drawn }

#[test]
fn outlines_filled_and_drawn() {
    // A box is where its numbers say, counted from the bottom; what is not closed is, and `re` in a turned space is turned.
    let one = look("1 0 0 rg 10 10 20 5 re f 0 0 1 rg 40 10 m 50 10 l 50 20 l 40 20 l f q 0 1 -1 0 60 30 cm 0 0 6 4 re f Q", "", &[]);
    assert!(all(&one, [10, 25, 30, 30], 0xFF0000) && all(&one, [40, 20, 50, 30], 0x0000FF) && all(&one, [56, 4, 60, 10], 0x0000FF));
    assert_eq!(one.dots.iter().filter(|&&dot| dot != PAPER).count(), 100 + 100 + 24);
    // A box in a box, both turned the same way: whole by one rule, a frame by the other; turned the other way, a frame by both.
    let two = look("0 g 5 5 20 20 re 10 10 10 10 re f 30 5 20 20 re 35 10 10 10 re f*", "", &[]);
    assert!(all(&two, [5, 15, 25, 35], 0) && all(&two, [35, 20, 45, 30], PAPER) && all(&two, [30, 15, 35, 35], 0));
    let back = look("5 5 20 20 re 10 10 m 10 20 l 20 20 l 20 10 l h f", "", &[]);
    assert!(all(&back, [10, 20, 20, 30], PAPER) && all(&back, [5, 15, 10, 35], 0));
    // Half a dot covered is half as dark; a curve goes where it must.
    let half = look("10.5 10 5 5 re f 30 20 m 30 30 40 30 40 20 c f", "", &[]);
    assert!((0x70..0x90).contains(&(half.at(10, 27) & 255)) && half.at(12, 27) == 0);
    assert!(half.at(35, 18) == 0 && half.at(35, 13) == 0 && half.at(35, 10) == PAPER && half.at(30, 12) == PAPER);
    // Pens: how wide, how lines end and join, dashes from a place on; a line of no width is a dot wide.
    let pens = look("4 w 10 35 m 20 35 l S 2 J 30 35 m 40 35 l S 0 J [4 2] 1 d 2 w 5 25 m 25 25 l S [] 0 d 0 w 5 20.5 m 25 20.5 l S 4 w 35 5 m 35 20 l 50 20 l S 1 j 0 0 m S", "", &[]);
    assert!(all(&pens, [10, 3, 20, 7], 0) && pens.at(9, 4) == PAPER && pens.at(20, 4) == PAPER && all(&pens, [28, 3, 42, 7], 0) && pens.at(27, 4) == PAPER && pens.at(42, 4) == PAPER);
    assert_eq!(rows(&pens, &[])[14][4..26], *".###..####..####..###.");
    assert!(all(&pens, [5, 19, 25, 20], 0) && pens.at(5, 18) == PAPER && pens.at(5, 20) == PAPER);
    assert!(all(&pens, [33, 18, 37, 35], 0) && pens.at(33, 18) == 0, "a corner with its point");
    // Round and cut corners lack the point.
    let round = look("8 w 1 j 10 10 m 10 25 l 25 25 l S 2 j 35 10 m 35 25 l 50 25 l S", "", &[]);
    assert!(round.at(6, 11) != 0 && round.at(31, 11) == PAPER && round.at(8, 13) == 0 && round.at(34, 12) == 0);
    // Filled and drawn at once, closed.
    let both = look("1 0 0 RG 0 1 0 rg 2 w 10 10 m 30 10 l 30 30 l b", "", &[]);
    assert!(both.at(25, 25) == 0x00FF00 && both.at(20, 30) == 0xFF0000 && both.at(20, 20) >> 16 > 0xC0 && both.at(10, 12) == PAPER);
}

#[test]
fn outlines_that_cut_what_comes_after() {
    let cut = look("q 10 10 20 20 re W n 0 g 0 0 60 40 re f Q 1 0 0 rg 40 0 5 40 re f", "", &[]);
    assert!(all(&cut, [10, 10, 30, 30], 0) && all(&cut, [40, 0, 45, 40], 0xFF0000));
    assert_eq!(cut.dots.iter().filter(|&&dot| dot != PAPER).count(), 400 + 200);
    // Two of them: what is in both. One of them is not level.
    let two = look("0 0 m 40 0 l 0 40 l h W n 0 0 10 40 re W n 0 g 0 0 60 40 re f", "", &[]);
    assert!(two.at(5, 20) == 0 && two.at(5, 1) == PAPER && two.at(12, 35) == PAPER && two.at(1, 38) == 0);
    // An outline that holds nothing lets nothing through; the filling of one that cuts is not cut by it.
    assert!(look("W n 0 g 0 0 60 40 re f", "", &[]).at(5, 5) == 0, "no outline at all cuts nothing");
    assert!(all(&look("5 5 0 0 re W n 0 g 0 0 60 40 re f", "", &[]), [0, 0, 60, 30], PAPER));
    // A page shown in part and turned; an unit of its own.
    let turned = draw(&sheet_of("1 0 0 rg 10 10 20 10 re f", "", "/MediaBox [0 0 60 40] /CropBox [10 10 40 30] /Rotate 90", &[]), 0, 1.0);
    assert_eq!((turned.wide, turned.dots.len()), (20, 600));
    assert!(all(&turned, [0, 0, 10, 20], 0xFF0000) && turned.at(10, 5) == PAPER && turned.at(5, 20) == PAPER);
    let twice = draw(&sheet_of("0 g 10 10 20 10 re f", "", "/MediaBox [0 0 60 40] /UserUnit 2", &[]), 0, 0.5);
    assert!(twice.wide == 60 && all(&twice, [10, 20, 30, 30], 0));
}

#[test]
fn colours_of_every_space() {
    let spaces = "/ColorSpace << /List [/Indexed /DeviceRGB 2 <FF0000 00FF00 0000FF>] /Ink [/Separation /Mine /DeviceRGB << /FunctionType 2 /Domain [0 1] /C0 [1 1 1] /C1 [0 0.5 1] /N 1 >>] \
        /None [/Separation /None /DeviceGray << /FunctionType 2 /Domain [0 1] /N 1 >>] /Lab [/Lab << /WhitePoint [0.9505 1 1.089] /Range [-100 100 -100 100] >>] /Profile [/ICCBased 5 0 R] \
        /Two [/DeviceN [/A /B] /DeviceRGB << /FunctionType 4 /Domain [0 1 0 1] /Range [0 1 0 1 0 1] /Length 6 0 R >>] >>";
    let boxes = ["0.5 g", "0 1 1 rg", "0 0 0 0 k", "/List cs 1 sc", "/Ink cs 1 scn", "/Ink cs 0.5 scn", "/Lab cs 100 0 0 sc", "/Lab cs 0 0 0 sc", "/Profile cs 0 0 1 sc", "/DeviceRGB cs", "/Lab cs 53.24 80.09 67.2 sc"];
    let drawn: String = boxes.iter().enumerate().map(|(i, how)| format!("{how} {} 10 5 5 re f ", i * 5)).collect();
    let page = look(&(drawn + "/None cs 1 scn 0 0 60 40 re f"), spaces, &[&stream("/N 3", b"not looked into")]);
    let got: Vec<u32> = (0..boxes.len()).map(|i| page.at(i * 5 + 2, 27)).collect();
    let want = [0x808080, 0x00FFFF, 0xFFFFFF, 0x00FF00, 0x0080FF, 0x80C0FF, 0xFFFFFF, 0, 0x0000FF, 0, 0xFF0000];
    for (i, (&got, want)) in got.iter().zip(want).enumerate() { assert!(apart(got, want) <= 2, "{}: {got:06x}, not {want:06x}", boxes[i]); }
    // Black ink alone is black enough to read by; all four are darker.
    let inks = look("0 0 0 1 k 0 0 10 40 re f 1 1 1 1 k 10 0 10 40 re f 0 1 1 0 k 20 0 10 40 re f", "", &[]);
    assert!(inks.at(5, 5) >> 16 < 48 && inks.at(15, 5) == 0 && inks.at(25, 5) >> 16 > 200 && (inks.at(25, 5) & 255) < 64);
}

#[test]
fn functions_of_each_kind() {
    use pdf::function::Function;
    let file = sheet("", "", &[&stream("/FunctionType 0 /Domain [0 1] /Range [0 1 0 100] /Size [3] /BitsPerSample 8", &[0, 255, 255, 0, 0, 255]),
        &stream("/FunctionType 4 /Domain [-10 10 -10 10] /Range [-100 100 -100 100]", b"{ 2 copy add 3 1 roll exch sub abs dup 5 gt { pop 5 } { 2 mul } ifelse }"),
        &stream("/FunctionType 4 /Domain [0 1] /Range [0 1]", b"{ 360 mul sin 2 div 0.5 add }"),
        &stream("/FunctionType 0 /Domain [0 1 0 1] /Range [0 1] /Size [2 2] /BitsPerSample 4", &[0x0F, 0xF0]),
        &stream("/FunctionType 4 /Domain [0 9] /Range [-999 999 -999 999 -999 999]", b"{ cvi dup 3 bitshift exch dup 5 idiv exch 5 mod neg }"),
    ]).file;
    let value = |text: &str| pdf::value::Reader::new(text.as_bytes(), 0).value().unwrap().unwrap();
    let of = |text: &str, all: &[f64]| Function::new(&file, &value(text)).unwrap().of(all).iter().map(|n| (n * 1000.0).round() / 1000.0).collect::<Vec<_>>();
    assert_eq!(of("5 0 R", &[0.25]), [0.5, 50.0]);
    assert_eq!(of("5 0 R", &[7.0]), [0.0, 100.0]);
    assert_eq!((of("6 0 R", &[3.0, 1.0]), of("6 0 R", &[9.0, 1.0])), (vec![4.0, 4.0], vec![10.0, 5.0]));
    assert_eq!((of("7 0 R", &[0.25]), of("7 0 R", &[0.75])), (vec![1.0], vec![0.0]));
    assert_eq!((of("8 0 R", &[0.5, 0.0]), of("8 0 R", &[1.0, 1.0]), of("8 0 R", &[0.5, 0.5])), (vec![0.5], vec![0.0], vec![0.5]));
    assert_eq!(of("9 0 R", &[7.0]), [56.0, 1.0, -2.0]);
    assert_eq!(of("<< /FunctionType 2 /Domain [0 1] /C0 [1 0] /C1 [0 10] /N 2 >>", &[0.5]), [0.75, 2.5]);
    let joined = "<< /FunctionType 3 /Domain [0 1] /Bounds [0.5] /Encode [0 1 1 0] /Functions [<< /FunctionType 2 /Domain [0 1] /N 1 >> << /FunctionType 2 /Domain [0 1] /N 1 >>] >>";
    assert_eq!([0.0, 0.25, 0.5, 0.75, 1.0].map(|n| of(joined, &[n])[0]), [0.0, 0.5, 1.0, 0.5, 0.0]);
    for bad in ["<< /FunctionType 9 >>", "<< /FunctionType 3 /Functions [] >>", "null", "[]"] { assert!(Function::new(&file, &value(bad)).is_none(), "{bad}"); }
}

#[test]
fn what_is_seen_through() {
    let states = "/ExtGState << /Half << /ca 0.5 /CA 0.5 >> /Mul << /BM /Multiply >> /Scr << /BM [/Unheard /Screen] >> /Soft << /SMask << /S /Luminosity /G 5 0 R >> >> /Alpha << /SMask << /S /Alpha /G 6 0 R >> >> /No << /SMask /None >> /Diff << /BM /Difference >> /Lum << /BM /Luminosity >> >> \
        /XObject << /Pair 7 0 R /Loose 8 0 R >>";
    let more = [
        stream("/Type /XObject /Subtype /Form /BBox [0 0 60 40] /Group << /S /Transparency /CS /DeviceGray >>", b"0.5 g 0 0 30 40 re f 1 g 30 0 15 40 re f"),
        stream("/Type /XObject /Subtype /Form /BBox [0 0 60 40] /Group << /S /Transparency >>", b"0 g 0 0 30 40 re f"),
        stream("/Type /XObject /Subtype /Form /BBox [0 0 20 20] /Group << /S /Transparency >>", b"0 g 0 0 10 10 re f 5 5 10 10 re f"),
        stream("/Type /XObject /Subtype /Form /BBox [0 0 20 20]", b"0 g 0 0 10 10 re f 5 5 10 10 re f"),
    ];
    let more: Vec<&[u8]> = more.iter().map(|one| &one[..]).collect();
    // Half of black on white, twice over: three quarters.
    let half = look("/Half gs 0 g 0 0 20 20 re f 10 10 20 20 re f 0 G 4 w 40 0 m 40 40 l S", states, &more);
    for (x, y, n) in [(5, 35, 128), (15, 25, 64), (25, 15, 128), (40, 5, 128)] { assert!(apart(half.at(x, y), n * 0x10101) <= 2, "{x}, {y}: {:06x}", half.at(x, y)); }
    // Of a group each dot is seen through once, of a form that is none each filling.
    let pair = look("/Half gs /Pair Do 1 0 0 1 30 0 cm /Loose Do", states, &more);
    assert!(apart(pair.at(7, 32), 0x808080) <= 2 && apart(pair.at(12, 27), 0x808080) <= 2 && apart(pair.at(37, 32), 0x404040) <= 2);
    // Colours by one another; the first of several names that is known.
    let blend = look("1 1 0 rg 0 0 60 20 re f /Mul gs 0 1 1 rg 0 0 10 40 re f /Scr gs 0 0 0.5 rg 10 0 10 20 re f /Diff gs 1 1 1 rg 20 0 10 20 re f /Lum gs 0 g 30 0 10 20 re f", states, &more);
    assert_eq!([(5, 35), (5, 5), (15, 35), (25, 35), (35, 35)].map(|(x, y)| blend.at(x, y)), [0x00FF00, 0x00FFFF, 0xFFFF80, 0x0000FF, 0x000000]);
    // Masks by light and by what is covered, and none again.
    let soft = look("0 g q /Soft gs 0 20 60 20 re f Q q /Alpha gs 0 0 60 10 re f /No gs 0 10 60 5 re f Q", states, &more);
    let got = [(10, 10), (35, 10), (50, 10), (10, 35), (35, 35), (50, 28)].map(|(x, y)| soft.at(x, y));
    assert!(got.iter().zip([0x808080, 0, PAPER, 0, PAPER, 0]).all(|(&got, want)| apart(got, want) <= 2), "{got:06x?}");
}

#[test]
fn colours_that_go_from_one_to_another() {
    let way = "<< /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >>";
    // Triangles: a flag, two numbers of 8 bits for the place, three for the colour.
    let mesh = stream("/ShadingType 4 /ColorSpace /DeviceRGB /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 51 0 51 0 1 0 1 0 1]", &[0, 0, 0, 255, 0, 0, 0, 200, 0, 0, 255, 0, 0, 0, 200, 0, 0, 255, 1, 200, 200, 255, 255, 255]);
    let grid = stream("/ShadingType 5 /ColorSpace /DeviceGray /BitsPerCoordinate 8 /BitsPerComponent 8 /VerticesPerRow 2 /Decode [0 51 0 51 0 1]", &[0, 0, 0, 200, 0, 0, 0, 200, 255, 200, 200, 255]);
    // A patch with straight sides: 12 places around it and 4 inside, or 12 alone.
    let round: Vec<u8> = [(0, 0), (0, 60), (0, 120), (0, 180), (60, 180), (120, 180), (180, 180), (180, 120), (180, 60), (180, 0), (120, 0), (60, 0)].iter().flat_map(|&(x, y)| [x, y]).collect();
    let coons = stream("/ShadingType 6 /ColorSpace /DeviceGray /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 51 0 51 0 1]", &[&[0][..], &round, &[0, 255, 255, 0]].concat());
    let tensor = stream("/ShadingType 7 /ColorSpace /DeviceGray /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 51 0 51 0 1]", &[&[0][..], &round, &[60, 60, 60, 120, 120, 120, 120, 60], &[0, 255, 255, 0]].concat());
    let shades = format!("/Shading << /Along << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [10 0 50 0] /Function {way} >> /On << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [10 0 50 0] /Extend [true true] /Function {way} >> \
        /Round << /ShadingType 3 /ColorSpace /DeviceRGB /Coords [20 20 0 20 20 10] /Function {way} >> /Mesh 5 0 R /Grid 6 0 R /Coons 7 0 R /Tensor 8 0 R /By << /ShadingType 1 /ColorSpace /DeviceGray /Domain [0 60 0 40] /Function << /FunctionType 4 /Domain [0 60 0 40] /Range [0 1] /Length 9 >> >> >> \
        /Pattern << /P << /PatternType 2 /Shading << /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 60 0] /Function {way} >> /Matrix [1 0 0 1 0 0] >> >>");
    let more: [&[u8]; 4] = [&mesh, &grid, &coons, &tensor];
    let of = |drawn: &str| look(drawn, &shades, &more);
    let along = of("/Along sh");
    assert!(along.at(9, 20) == PAPER && along.at(50, 20) == PAPER && apart(along.at(10, 0), 0xFC0003) < 6 && apart(along.at(30, 39), 0x7F0080) < 6 && apart(along.at(49, 20), 0x0300FC) < 6);
    let on = of("q 0 0 60 20 re W n /On sh Q");
    assert!(on.at(0, 30) == 0xFF0000 && on.at(59, 30) == 0x0000FF && on.at(0, 10) == PAPER);
    let round = of("/Round sh");
    assert!(round.at(20, 20) >> 16 > 0xE0 && apart(round.at(24, 20), 0x8C0073) < 12 && round.at(29, 20) & 255 > 0xE0 && round.at(31, 20) == PAPER && round.at(28, 12) == PAPER);
    // The filling takes its colour from where it is.
    let filled = of("/Pattern cs /P scn 0 0 60 10 re f 1 0 0 1 0 20 cm 20 0 20 10 re f");
    assert!(apart(filled.at(30, 35), 0x7D0082) < 6 && apart(filled.at(30, 15), 0x7D0082) < 6 && filled.at(10, 15) == PAPER && filled.at(1, 35) >> 16 > 0xF0);
    let mesh = of("/Mesh sh");
    assert!(mesh.at(1, 38) >> 16 > 0xE0 && mesh.at(37, 38) >> 8 & 255 > 0xD0 && mesh.at(1, 2) & 255 > 0xD0 && apart(mesh.at(38, 1), 0xFFFFFF) < 30 && mesh.at(45, 20) == PAPER);
    let grid = of("/Grid sh");
    assert!((apart(grid.at(20, 20), 0x808080) < 8) && grid.at(5, 38) & 255 < 16 && grid.at(5, 1) & 255 > 240);
    for name in ["Coons", "Tensor"] { let patch = of(&format!("/{name} sh")); assert!(patch.at(1, 38) & 255 < 24 && patch.at(1, 6) & 255 > 230 && patch.at(34, 6) & 255 > 230 && patch.at(34, 38) & 255 < 24 && apart(patch.at(18, 22), 0x808080) < 12 && patch.at(37, 20) == PAPER, "{name}"); }
}

#[test]
fn tiles_and_forms() {
    let own = stream("/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 5 5] /XStep 10 /YStep 10 /Resources << >>", b"1 0 0 rg 0 0 5 5 re f");
    let bare = stream("/Type /Pattern /PatternType 1 /PaintType 2 /TilingType 1 /BBox [0 0 2 2] /XStep 4 /YStep 4 /Matrix [1 0 0 1 1 1] /Resources << >>", b"1 0 0 rg 0 0 2 2 re f");
    let form = stream("/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Matrix [2 0 0 2 0 0] /Resources << /XObject << /Self 7 0 R >> >>", b"0 0 1 rg -5 -5 100 100 re f q 0.5 0 0 0.5 0 0 cm /Self Do Q");
    let tiles = "/Pattern << /Own 5 0 R /Bare 6 0 R >> /ColorSpace << /B [/Pattern /DeviceRGB] >> /XObject << /Self 7 0 R >>";
    let more: [&[u8]; 3] = [&own, &bare, &form];
    let page = look("/Pattern cs /Own scn 0 0 60 20 re f /B cs 0 1 0 /Bare scn 0 20 60 20 re f", tiles, &more);
    assert!(all(&page, [0, 35, 5, 40], 0xFF0000) && all(&page, [50, 25, 55, 30], 0xFF0000) && all(&page, [5, 20, 10, 40], PAPER) && all(&page, [0, 30, 60, 35], PAPER));
    // Tiles with no colours of their own take the one said, whatever they say; they lie from where they are set.
    assert!(all(&page, [1, 17, 3, 19], 0x00FF00) && all(&page, [5, 13, 7, 15], 0x00FF00) && page.at(3, 17) == PAPER && page.at(0, 18) == PAPER);
    // A form cuts at its box, and one within itself ends.
    let page = draw(&sheet("/Self Do", tiles, &more), 0, 1.0);
    assert!(all(&page, [0, 20, 20, 40], 0x0000FF) && all(&page, [20, 0, 60, 40], PAPER) && all(&page, [0, 0, 60, 20], PAPER));
}

#[test]
fn what_is_hidden_and_what_is_set_on_top() {
    // Parts that a reader may turn off: number 90 is on, 91 off.
    let mut more: Vec<Vec<u8>> = vec![b"null".to_vec(); 87];
    more[85] = b"<< /Type /OCG /Name (on) >>".to_vec();
    more[86] = b"<< /Type /OCG /Name (off) >>".to_vec();
    more[0] = b"<< /Type /OCMD /OCGs [90 0 R 91 0 R] /P /AllOn >>".to_vec();
    more[1] = stream("/Type /XObject /Subtype /Form /BBox [0 0 1 1]", b"0 1 0 rg 0 0 1 1 re f");
    more[2] = b"<< /Type /Annot /Subtype /Stamp /Rect [40 0 60 10] /AP << /N 6 0 R >> >>".to_vec();
    more[3] = b"<< /Type /Annot /Subtype /Stamp /Rect [0 0 60 40] /F 2 /AP << /N 6 0 R >> >>".to_vec();
    more[4] = b"<< /Type /Annot /Subtype /Widget /Rect [40 10 60 20] /AS /Yes /AP << /N << /Yes 6 0 R /Off 10 0 R >> >> >>".to_vec();
    more[6] = b"<< /Type /Annot /Subtype /Link /Rect [10 10 30 30] /Border [0 0 2] /C [1 0 0] >>".to_vec();
    more[7] = b"<< /Type /Annot /Subtype /Link /Rect [0 30 60 40] >>".to_vec();
    more[8] = b"<< /Type /Annot /Subtype /Link /Rect [0 0 20 6] /BS << /W 1 /S /U >> >>".to_vec();
    let more: Vec<&[u8]> = more.iter().map(|one| &one[..]).collect();
    let page = draw(&sheet_of("/OC /On BDC 0 g 0 35 5 5 re f EMC /OC /Off BDC 5 35 5 5 re f /Some BMC 10 35 5 5 re f EMC EMC /OC /Both BDC 15 35 5 5 re f EMC 20 35 5 5 re f",
        "/Properties << /On 90 0 R /Off 91 0 R /Both 5 0 R >>", "/MediaBox [0 0 60 40] /Annots [7 0 R 8 0 R 9 0 R 11 0 R 12 0 R 13 0 R]", &more), 0, 1.0);
    assert!(all(&page, [0, 0, 5, 5], 0) && all(&page, [5, 0, 20, 5], PAPER) && all(&page, [20, 0, 25, 5], 0) && all(&page, [25, 0, 60, 10], PAPER));
    assert!(all(&page, [40, 30, 60, 40], 0x00FF00) && all(&page, [40, 20, 60, 30], 0x00FF00));
    assert!(all(&page, [10, 10, 30, 12], 0xFF0000) && all(&page, [28, 10, 30, 30], 0xFF0000) && all(&page, [12, 12, 28, 28], PAPER) && all(&page, [0, 39, 20, 40], 0) && all(&page, [0, 34, 9, 39], PAPER));
}

#[test]
fn pictures_among_the_words_of_a_page() {
    let inline = "q 20 0 0 20 10 10 cm BI /W 2 /H 2 /CS /RGB /BPC 8 /F /AHx ID FF000000FF000000FFFFFF00> EI Q 0 g 40 10 5 5 re f";
    let page = look(inline, "", &[]);
    assert!(page.at(11, 11) == 0xFF0000 && page.at(28, 11) == 0x00FF00 && page.at(11, 28) == 0x0000FF && page.at(28, 28) == 0xFFFF00 && all(&page, [40, 25, 45, 30], 0));
    // Bytes that look like its end; one turned upside down.
    let page = look("q 10 0 0 -10 0 20 cm BI /W 4 /H 1 /CS /G /BPC 8 ID \0EI \u{1} EI Q 1 0 0 rg 20 0 5 5 re f", "", &[]);
    assert!(page.at(1, 25) & 255 < 16 && page.at(5, 19) == PAPER && all(&page, [20, 35, 25, 40], 0xFF0000));
    // What cannot be read is told, and the rest is drawn.
    let lost = draw(&sheet("/P Do 0 g 0 0 5 5 re f", "/XObject << /P 5 0 R >>", &[&stream("/Type /XObject /Subtype /Image /Width 9 /Height 9 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /JPXDecode", b"no picture")]), 0, 1.0);
    assert!(!lost.lacking.is_empty() && all(&lost, [0, 35, 5, 40], 0));
    // Nobody waits for the page any more.
    let book = sheet(inline, "", &[]);
    let (layer, _) = page_of(&book, &|| false);
    assert_eq!(layer.pixels.len(), 2400);
}

fn page_of(book: &Document, wanted: &dyn Fn() -> bool) -> (pdf::layer::Layer, Vec<String>) {
    let (layer, lacking) = page(&book.file, &book.pages[0], 1.0, [0, 0, 60, 40], &mut Store::default(), wanted);
    (layer, lacking.iter().map(|one| one.to_string()).collect())
}

// ---- Letters ----

/// What a Type 1 font locks its glyphs with (Adobe Type 1 Font Format, 7).
fn locked(mut key: u16, before: usize, data: &[u8]) -> Vec<u8> {
    vec![0; before].iter().chain(data).map(|&b| { let own = b ^ (key >> 8) as u8; key = (own as u16).wrapping_add(key).wrapping_mul(52845).wrapping_add(22719); own }).collect()
}

/// The words of a glyph: numbers of 1 to 5 bytes, commands by their names.
fn glyph(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        if let Ok(n) = word.parse::<i32>() {
            match n { -107..=107 => out.push((n + 139) as u8), 108..=1131 => out.extend([((n - 108) >> 8) as u8 + 247, (n - 108) as u8]), -1131..=-108 => out.extend([((-n - 108) >> 8) as u8 + 251, (-n - 108) as u8]), _ => { out.push(255); out.extend(n.to_be_bytes()); } }
        } else {
            out.extend(match word { "hsbw" => &[13][..], "rmoveto" => &[21], "hmoveto" => &[22], "vmoveto" => &[4], "rlineto" => &[5], "hlineto" => &[6], "vlineto" => &[7], "rrcurveto" => &[8], "closepath" => &[9], "callsubr" => &[10], "return" => &[11], "endchar" => &[14], "vhcurveto" => &[30], "hvcurveto" => &[31], "seac" => &[12, 6], "div" => &[12, 12], "callothersubr" => &[12, 16], "pop" => &[12, 17], "setcurrentpoint" => &[12, 33], other => panic!("{other}") });
        }
    }
    out
}

/// A font of the first kind with boxes for letters, as a file of its kind has it.
fn boxes(binary: bool) -> (Vec<u8>, [usize; 3]) {
    let head = b"%!PS-AdobeFont-1.0: Boxes\n/FontName /Boxes def\n/FontMatrix [0.001 0 0 0.001 0 0] readonly def\n/Encoding 256 array\n0 1 255 {1 index exch /.notdef put} for\ndup 65 /box put\ndup 66 /low put\ndup 67 /both put\ndup 68 /bent put\nreadonly def\ncurrentfile eexec\n".to_vec();
    let mut own = b"dup /Private 9 dict dup begin /lenIV 4 def /Subrs 6 array\n".to_vec();
    let put = |own: &mut Vec<u8>, head: String, code: &str, tail: &str| { let code = locked(4330, 4, &glyph(code)); own.extend(format!("{head} {} RD ", code.len()).bytes()); own.extend(code); own.extend(tail.bytes()); };
    // The standard's first four: a curve that is flat at small sizes, and the change of hints.
    for (i, code) in ["3 0 callothersubr pop pop setcurrentpoint return", "0 1 callothersubr return", "0 2 callothersubr return", "return", "1 3 callothersubr pop callsubr", "500 hlineto return"].iter().enumerate() { put(&mut own, format!("dup {i}"), code, " NP\n"); }
    own.extend(b"ND 2 index /CharStrings 5 dict dup begin\n");
    for (name, code) in [
        (".notdef", "0 250 hsbw endchar"),
        ("box", "100 1400 2 div hsbw 0 vmoveto 5 callsubr 700 vlineto -500 hlineto closepath endchar"),
        ("low", "0 700 hsbw 100 -200 rmoveto 500 0 rlineto 0 200 rlineto -500 0 rlineto closepath endchar"),
        // An accented letter: the box and the low one moved up by 900; their codes in the standard's set are of `A` and `B`.
        ("both", "100 700 hsbw 0 -100 900 65 66 seac"),
        // The top side is a curve of two parts that is bent by 10.
        ("bent", "100 700 hsbw 0 hmoveto 500 hlineto 500 vlineto 1 callsubr -250 0 rmoveto 2 callsubr 0 0 rmoveto 2 callsubr -50 10 rmoveto 2 callsubr -200 0 rmoveto 2 callsubr 200 0 rmoveto 2 callsubr -100 -10 rmoveto 2 callsubr -100 0 rmoveto 2 callsubr 50 100 500 0 callsubr closepath endchar"),
        ("A", "100 700 hsbw 0 vmoveto 5 callsubr 700 vlineto -500 hlineto closepath endchar"),
        ("B", "0 700 hsbw 100 -200 rmoveto 500 0 rlineto 0 200 rlineto -500 0 rlineto closepath endchar"),
    ] { put(&mut own, format!("/{name}"), code, " ND\n"); }
    own.extend(b"end end readonly put noaccess put dup /FontName get exch definefont pop mark currentfile closefile\n");
    let own = locked(55665, 4, &own);
    let own = if binary { own } else { own.iter().map(|b| format!("{b:02x}")).collect::<String>().into_bytes() };
    let tail = [&b"\n"[..], &b"0".repeat(64), b"\ncleartomark\n"].concat();
    let lengths = [head.len(), own.len(), tail.len()];
    ([head, own, tail].concat(), lengths)
}

#[test]
fn letters_of_fonts_that_a_file_brings() {
    for binary in [true, false] {
        let (font, [a, b, c]) = boxes(binary);
        let more: [&[u8]; 3] = [
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Boxes /FirstChar 65 /LastChar 69 /Widths [700 700 700 700 700] /FontDescriptor 6 0 R /Encoding << /Differences [69 /box] >> >>",
            b"<< /Type /FontDescriptor /FontName /Boxes /Flags 4 /FontFile 7 0 R /MissingWidth 100 >>", &stream(&format!("/Length1 {a} /Length2 {b} /Length3 {c}"), &font)];
        let text = |words: &str| look(&format!("BT /F 20 Tf {words} ET"), "/Font << /F 5 0 R >>", &more);
        // Each box is 10 wide and 14 high, 2 from the left; the next letter is 14 further.
        let page = text("0 g 5 10 Td (AB) Tj 14 0 Td (E) Tj 0 1 0 rg 2 0 Td (E) Tj");
        assert!(all(&page, [7, 16, 17, 30], 0) && page.at(6, 20) == PAPER && page.at(18, 20) == PAPER && all(&page, [23, 16, 33, 30], 0x00FF00), "{:#?}", rows(&page, &[(0x00FF00, 'g')]));
        assert!(all(&page, [21, 30, 31, 34], 0));
        let page = text("5 5 Td (C) Tj 30 0 Td (D) Tj");
        assert!(all(&page, [7, 21, 17, 35], 0) && all(&page, [7, 17, 17, 21], 0) && page.at(12, 16) == PAPER, "{:#?}", rows(&page, &[]));
        assert!(all(&page, [37, 25, 47, 35], 0) && page.at(42, 24) != 0, "{:#?}", rows(&page, &[]));
        // Space between letters and words, wide letters, lines, raised ones, rows with moves, a matrix that turns.
        let page = text("1 Tc 50 Tz 20 TL 0 25 Td (A) ' 3 Ts (A) Tj 0 Ts [(A) -500 (A)] TJ");
        let from: Vec<usize> = (0..60).filter(|&x| (x == 0 || page.at(x - 1, 33) == PAPER) && page.at(x, 33) != PAPER).collect();
        assert_eq!((from, page.at(10, 34), page.at(4, 34)), (vec![1, 16, 28], PAPER, 0), "{:#?}", rows(&page, &[]));
        let turned = text("0 1 -1 0 30 5 Tm (A) Tj");
        assert!(all(&turned, [16, 23, 30, 33], 0) && turned.at(15, 28) == PAPER);
        // Only sides; nothing; what cuts.
        let sides = text("1 Tr 2 w 5 10 Td (A) Tj");
        assert!(sides.at(12, 23) == PAPER && all(&sides, [6, 15, 18, 17], 0));
        assert!(all(&text("3 Tr 5 10 Td (A) Tj"), [0, 0, 60, 40], PAPER));
        let cut = look("q BT /F 20 Tf 7 Tr 5 10 Td (A) Tj ET 1 0 0 rg 0 0 60 40 re f Q 0 0 1 rg 50 0 5 5 re f", "/Font << /F 5 0 R >>", &more);
        assert!(all(&cut, [7, 16, 17, 30], 0xFF0000) && cut.at(6, 20) == PAPER && all(&cut, [50, 35, 55, 40], 0x0000FF));
    }
}

#[test]
fn letters_by_glyphs_and_by_drawings() {
    let font = std::fs::read("third_party/fonts/PTSerif-Regular.ttf").unwrap();
    let own = opentype::Font::new(font.clone(), 0).unwrap();
    let glyph = |c: char| own.glyph(c).unwrap();
    let file = stream(&format!("/Length1 {}", font.len()), &font);
    // By numbers of two bytes that are the glyphs', by a list of glyphs, by a map of codes, and by letters.
    let list: Vec<u8> = [0, glyph('Ж'), glyph('l')].iter().flat_map(|n: &u16| n.to_be_bytes()).collect();
    let map = b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /Own def 1 begincodespacerange <00> <7F> endcodespacerange 1 begincodespacerange <8000> <FFFF> endcodespacerange\n1 begincidchar <41> 1 endcidchar 1 begincidrange <8001> <8002> 1 endcidrange endcmap".to_vec();
    let of = |encoding: &str, glyphs: &str| format!("<< /Type /Font /Subtype /Type0 /BaseFont /P /Encoding {encoding} /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /P /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 6 0 R /DW 1000 /W [1 [900 300] {0} {0} 900] {glyphs} >>] >>", glyph('Ж')).into_bytes();
    let more: Vec<Vec<u8>> = vec![
        of("/Identity-H", ""), b"<< /Type /FontDescriptor /FontName /P /Flags 32 /FontFile2 7 0 R >>".to_vec(), file, of("/Identity-H", "/CIDToGIDMap 9 0 R"), stream("", &list), of("11 0 R", "/CIDToGIDMap 9 0 R"), stream("/Type /CMap /CMapName /Own", &map),
        b"<< /Type /Font /Subtype /TrueType /BaseFont /P /FirstChar 0 /LastChar 0 /Widths [0] /FontDescriptor 6 0 R /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /afii10024 /l] >> >>".to_vec(),
        // Letters that are drawn: the first says no colour and takes the text's, the second has its own.
        b"<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1 1] /FontMatrix [0.1 0 0 0.1 0 0] /FirstChar 97 /LastChar 98 /Widths [10 5] /Encoding << /Differences [97 /one /two] >> /CharProcs << /one 14 0 R /two 15 0 R >> /Resources << >> >>".to_vec(),
        stream("", b"10 0 0 0 8 8 d1 1 0 0 rg 0 0 8 8 re f"), stream("", b"5 0 d0 1 0 0 rg 0 0 4 4 re f"),
    ];
    let more: Vec<&[u8]> = more.iter().map(|one| &one[..]).collect();
    let fonts = "/Font << /By 5 0 R /List 8 0 R /Map 10 0 R /Letters 12 0 R /Drawn 13 0 R >>";
    let text = |words: &str| look(&format!("BT {words} ET"), fonts, &more);
    let zh = text(&format!("/By 30 Tf 5 10 Td <{:04X}> Tj", glyph('Ж')));
    assert!(zh.dots.iter().filter(|&&dot| dot == 0).count() > 100, "{:#?}", rows(&zh, &[]));
    for words in ["/List 30 Tf 5 10 Td <0001> Tj", "/Map 30 Tf 5 10 Td <41> Tj", "/Map 30 Tf 5 10 Td <8001> Tj", "/Letters 30 Tf 5 10 Td (A) Tj"] { assert!(text(words).dots == zh.dots, "{words}"); }
    // The second letter stands where the first one's width says.
    let two = text("/Map 20 Tf 5 10 Td <418002> Tj");
    let one = text("/Map 20 Tf 23 10 Td <8002> Tj");
    assert!((23..60).all(|x| (0..40).all(|y| x < 25 || two.at(x, y) == one.at(x, y))), "{:#?}", rows(&two, &[]));
    let drawn = text("/Drawn 10 Tf 0 0 1 rg 5 10 Td (aba) Tj");
    assert!(all(&drawn, [5, 22, 13, 30], 0x0000FF) && all(&drawn, [15, 26, 19, 30], 0xFF0000) && all(&drawn, [20, 22, 28, 30], 0x0000FF));
    // Fonts that are not in the file: letters of about the right shape, as wide as they should be.
    for (font, width) in [("Helvetica", 667), ("Times-Roman", 722), ("Courier", 600), ("Unheard-Of", 500)] {
        let own = format!("<< /Type /Font /Subtype /Type1 /BaseFont /{font} {} >>", if font == "Unheard-Of" { "/FirstChar 65 /LastChar 65 /Widths [500]" } else { "" });
        let page = look("BT /F 40 Tf 2 5 Td (A) Tj 1 0 0 rg /F 20 Tf (A) Tj ET", "/Font << /F 5 0 R >>", &[own.as_bytes()]);
        let black: Vec<usize> = (0..60).filter(|&x| (0..40).any(|y| page.at(x, y) == 0)).collect();
        let red = (0..60).find(|&x| (0..40).any(|y| page.at(x, y) == 0xFF0000)).unwrap();
        let next = 2 + width * 40 / 1000;
        assert!(black.len() > 10 && *black.last().unwrap() <= next && (next..next + 5).contains(&red), "{font}: {black:?}, {red}");
    }
}

/// Files with bytes changed, cut and doubled: what can be drawn is, and none runs away.
#[test]
fn damaged_pages_are_drawn_as_far_as_they_can_be() {
    let whole = std::fs::read("tests/data/read/pdf/pictures.pdf").unwrap();
    let rounds = std::env::var("MIND_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(60);
    let mut seed = std::env::var("MIND_SEED").ok().and_then(|n| n.parse().ok()).unwrap_or(0x9E3779B9_7F4A7C15u64);
    let mut next = |most: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 20) as usize % most };
    let mut drawn = 0;
    for _ in 0..rounds {
        let mut data = whole.clone();
        // Bytes of the pictures: about one of 2000 is changed.
        for _ in 0..1 + next(100) { let at = next(data.len()); data[at] = match next(3) { 0 => next(256) as u8, 1 => data[at] ^ 1 << next(8), _ => [0, 0xFF][next(2)] }; }
        let Ok(book) = Document::open(data, b"") else { continue };
        for nth in 0..book.pages.len() {
            let size = book.pages[nth].size();
            if size.0 > 3000.0 || size.1 > 3000.0 || !(size.0 > 0.0 && size.1 > 0.0) { continue; }
            let (layer, _) = page(&book.file, &book.pages[nth], 1.0, [0, 0, size.0 as i32 + 1, size.1 as i32 + 1], &mut Store::default(), &|| true);
            drawn += layer.pixels.len().min(1);
        }
    }
    assert!(drawn > rounds * 20, "{drawn} pages");
}

/// Words in no order at all, with numbers of any size: each page ends, and soon.
#[test]
fn words_in_any_order_end() {
    // Each word with what it takes: numbers, a text, a list, or one of the names.
    const WORDS: &str = "q;Q;cm nnnnnn;w n;J n;j n;M n;d an;gs /N;gs /M;gs /O;m nn;l nn;l nn;c nnnnnn;v nnnn;y nnnn;h;re nnnn;re nnnn;re nnnn;S;s;f;f;f;F;f*;B;B*;b;b*;n;W;W*;BT;BT;ET;Tc n;Tw n;Tz n;TL n;Tf /Fn;Tf /Dn;Tr n;Ts n;Td nn;TD nn;Tm nnnnnn;T*;Tj t;Tj t;TJ a;' t;\" nnt;d0 nn;d1 nnnnnn;\
        CS /P;cs /P;cs /U;cs /L;SCN /T;scn /T;scn /S;scn nnn/T;sc n;G n;g n;RG nnn;rg nnn;K nnnn;k nnnn;sh /A;sh /R;sh /B;Do /X;Do /I;BMC /H;BDC /OC/H;EMC;EMC;BX";
    let words: Vec<(&str, &str)> = WORDS.split(';').map(|one| one.trim().split_once(' ').unwrap_or((one.trim(), ""))).collect();
    let (font, [a, b, c]) = boxes(true);
    let resources = "/Font << /F 5 0 R /D 8 0 R >> /ExtGState << /N << /ca 0.5 /CA 0.3 /LW 3 /D [[3 1] 0] >> /M << /BM /Multiply /SMask << /S /Luminosity /G 11 0 R >> >> /O << /SMask /None /BM /Luminosity >> >> /XObject << /X 11 0 R /I 12 0 R >> \
        /Pattern << /T 13 0 R /S << /PatternType 2 /Shading 14 0 R /Matrix [3 1 1 9 0 0] >> >> /Shading << /A 14 0 R /R 15 0 R /B 16 0 R >> /ColorSpace << /P /Pattern /U [/Pattern /DeviceRGB] /L [/Indexed /DeviceRGB 1 <FF00FF00FF00>] >> /Properties << /H 91 0 R >>";
    let more: Vec<Vec<u8>> = vec![
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Boxes /FirstChar 65 /LastChar 69 /Widths [700 700 0 -700 9999] /FontDescriptor 6 0 R >>".to_vec(), b"<< /Type /FontDescriptor /FontName /Boxes /Flags 4 /FontFile 7 0 R >>".to_vec(), stream(&format!("/Length1 {a} /Length2 {b} /Length3 {c}"), &font),
        format!("<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1 1] /FontMatrix [0.1 0 0 0.1 0 0] /FirstChar 65 /LastChar 66 /Widths [10 5] /Encoding << /Differences [65 /one /two] >> /CharProcs << /one 9 0 R /two 10 0 R >> /Resources << {resources} >> >>").into_bytes(),
        stream("", b"10 0 0 0 8 8 d1 0 0 8 8 re f /X Do"), stream("", b"5 0 d0 BT /D 1 Tf (AB) Tj ET /B sh"),
        stream(&format!("/Type /XObject /Subtype /Form /BBox [0 0 50 30] /Matrix [1 0.1 0 1 0 0] /Group << /S /Transparency /I true >> /Resources << {resources} >>"), b"0.7 g 0 0 30 40 re f /M gs /I Do /P cs /T scn 5 5 20 20 re B BT /D 9 Tf (AB) Tj ET"),
        stream("/Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceGray /BitsPerComponent 8 /SMask 17 0 R", &[0, 90, 180, 255]),
        stream(&format!("/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 5 5] /XStep 7 /YStep 0.5 /Resources << {resources} >>"), b"1 0 0 rg 0 0 5 5 re f /A sh /X Do"),
        b"<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [10 0 10 0.001] /Extend [true true] /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 0.3 >> >>".to_vec(),
        b"<< /ShadingType 3 /ColorSpace /DeviceRGB /Coords [20 20 0 26 20 6] /Extend [true true] /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >>".to_vec(),
        stream("/ShadingType 6 /ColorSpace /DeviceGray /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [-900 900 -900 900 0 1]", &(0..58).map(|n| if n == 0 || n == 29 { 0 } else { (n * 91 % 251) as u8 }).collect::<Vec<u8>>()),
        stream("/Type /XObject /Subtype /Image /Width 1 /Height 2 /ColorSpace /DeviceGray /BitsPerComponent 8", &[255, 60]),
    ];
    let more: Vec<&[u8]> = more.iter().map(|one| &one[..]).collect();
    let rounds = std::env::var("MIND_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(300);
    let mut seed = std::env::var("MIND_SEED").ok().and_then(|n| n.parse().ok()).unwrap_or(0x9E3779B9_7F4A7C15u64);
    let mut next = |most: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 20) as usize % most };
    let (mut painted, mut read, mut slowest) = (0, 0, (0, String::new()));
    for _ in 0..rounds {
        let mut text = String::new();
        for _ in 0..next(60) + 5 {
            let (word, takes) = words[next(words.len())];
            for one in takes.split_inclusive(|c: char| !c.is_ascii_alphabetic() || c.is_ascii_lowercase()) {
                match one {
                    // Now and then something else, or nothing.
                    _ if next(40) == 0 => text += ["null ", "(A) ", "[] ", "/None ", ""][next(5)],
                    "n" => match next(20) {
                        0..=9 => text += &format!("{} ", next(60)), 10..=14 => text += &format!("{}.{} ", next(3), next(100)), 15..=17 => text += &format!("-{} ", next(80)),
                        _ => text += ["1000000 ", "0.00001 ", "99999999999999999999 ", "-2147483648 ", "0 ", "0 "][next(6)],
                    },
                    "t" => text += ["(AB) ", "<41424344> ", "() "][next(3)],
                    "a" => text += ["[(A) 9 (B) -999999 (AA)] ", "[3 1] ", "[0 0] ", "[(BA) 200 (A)] "][next(4)],
                    name => { text += name; if !name.ends_with('/') { text.push(' '); } }
                }
            }
            text += word;
            text.push('\n');
        }
        let book = sheet(&text, resources, &more);
        if let Ok(path) = std::env::var("MIND_KEEP") { std::fs::write(path, &text).unwrap(); }
        let timed = || { let begun = std::time::Instant::now(); let (layer, _) = page_of(&book, &|| true); (layer, begun.elapsed().as_millis()) };
        let (layer, mut took) = timed();
        // Other work on the machine disturbs one drawing, not each of three.
        for _ in 0..2 { if took >= 5000 { took = took.min(timed().1); } }
        if took > 1000 && std::env::var("MIND_SEED").is_ok() { println!("---- {took} ms\n{text}"); }
        if took > slowest.0 { slowest = (took, text); }
        painted += layer.pixels.iter().any(|&dot| dot != 0xFFFF_FFFF) as usize;
        // Its letters make paragraphs, a box a character.
        let paras = pdf::text::paragraphs(&pdf::draw::letters(&book.file, &book.pages[0], &mut pdf::draw::Store::default(), &|| true));
        assert!(paras.iter().all(|para| para.boxes.len() == para.text.chars().count() && para.boxes.iter().flatten().all(|n| n.is_finite())));
        read += !paras.is_empty() as usize;
    }
    assert!(painted * 5 > rounds, "{painted} of {rounds}");
    assert!(read * 20 > rounds, "{read} of {rounds} have a text");
    assert!(slowest.0 < 5000, "{} ms:\n{}", slowest.0, slowest.1);
}
