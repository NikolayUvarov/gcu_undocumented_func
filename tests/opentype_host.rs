//! Host tests of scalable fonts (256-APP-0324): `mind::opentype`, `cff`, `raster` and `shape`, against what FreeType and
//! HarfBuzz make of the fonts in third_party/fonts (tests/data/fonts/reference.txt, written by scripts/font_reference.py),
//! a font of cubic curves made here, and fonts that are broken.
//! rustc --edition=2021 --test tests/opentype_host.rs -o /tmp/opentype_host && /tmp/opentype_host
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/inflate.rs"] mod inflate;
#[path = "../libmind/src/opentype.rs"] mod opentype;
#[path = "../libmind/src/cff.rs"] mod cff;
#[path = "../libmind/src/raster.rs"] mod raster;
#[path = "../libmind/src/shape.rs"] mod shape;

use opentype::{Bad, Font, Pen, UNIT};
use raster::{Mask, Raster, Rule, Scale};
use std::collections::BTreeMap;

const NAMES: [&str; 5] = ["PTSerif-Regular", "PTSerif-Italic", "PTSerif-Bold", "PTSerif-BoldItalic", "PTMono-Regular"];
fn bytes(name: &str) -> Vec<u8> { std::fs::read(format!("third_party/fonts/{name}.ttf")).unwrap() }
fn font(name: &str) -> Font { Font::new(bytes(name), 0).unwrap() }
fn chars(text: &str) -> Vec<char> { text.chars().collect() }
fn mask(font: &Font, glyph: u16, scale: Scale) -> Mask { let mut r = Raster::new(scale); assert!(font.outline(glyph, &mut r)); r.fill(4000, 4000, Rule::NonZero).unwrap() }

#[test]
fn a_font_tells_what_it_is() {
    let told: Vec<_> = NAMES.iter().map(|n| { let f = font(n); let s = f.style(); (s.family, s.weight, s.italic, s.fixed, f.units()) }).collect();
    let serif = |weight, italic| ("PT Serif".to_string(), weight, italic, false, 1000);
    assert_eq!(told, [serif(400, false), serif(400, true), serif(700, false), serif(700, true), ("PT Mono".to_string(), 400, false, true, 1000)]);
    // A file that is a part of the program is not copied.
    static WHOLE: &[u8] = include_bytes!("../third_party/fonts/PTSerif-Regular.ttf");
    let f = Font::new(WHOLE, 0).unwrap();
    assert_eq!(f.style(), font("PTSerif-Regular").style());
    let m = f.measures();
    assert_eq!((m.ascent, m.descent, m.gap, m.x_height, m.capital), (1039, 286, 0, 500, 700));
    assert!(m.underline < 0 && m.thickness > 0, "{m:?}");
    assert_eq!((f.glyph('A'), f.glyph('Ж'), f.glyph('α'), f.glyph('\u{1F600}')), (Some(36), Some(335), None, None));
    // The capital stands on the line and is as high as the font says.
    assert_eq!(f.bounds(f.glyph('H').unwrap()).map(|b| (b[1], b[3])), Some((0, 700)));
    assert_eq!(f.bounds(f.glyph(' ').unwrap()), None);
}

#[test]
fn glyphs_look_as_freetype_draws_them() {
    let fonts: BTreeMap<&str, Font> = NAMES.iter().map(|&n| (n, font(n))).collect();
    let mut seen = 0;
    for line in std::fs::read_to_string("tests/data/fonts/reference.txt").unwrap().lines().filter(|l| l.starts_with("mask ")) {
        let w: Vec<&str> = line.split(' ').collect();
        let n = |i: usize| w[i].parse::<i32>().unwrap();
        let (font, letter) = (&fonts[w[1]], w[3].chars().next().unwrap());
        let ours = mask(font, font.glyph(letter).unwrap(), Scale::new(n(2), font.units()));
        let cover: Vec<u8> = (0..w[8].len() / 2).map(|i| u8::from_str_radix(&w[8][2 * i..2 * i + 2], 16).unwrap()).collect();
        let theirs = Mask { left: n(4), top: n(5), width: n(6) as usize, height: n(7) as usize, cover };
        let at = |m: &Mask, x: i32, y: i32| { let (x, y) = (x - m.left, y - m.top); if x < 0 || y < 0 || x >= m.width as i32 || y >= m.height as i32 { 0 } else { m.cover[y as usize * m.width + x as usize] as i32 } };
        let (mut worst, mut sum, mut count) = (0, 0, 0);
        for y in ours.top.min(theirs.top)..(ours.top + ours.height as i32).max(theirs.top + theirs.height as i32) {
            for x in ours.left.min(theirs.left)..(ours.left + ours.width as i32).max(theirs.left + theirs.width as i32) {
                let off = (at(&ours, x, y) - at(&theirs, x, y)).abs();
                (worst, sum, count) = (worst.max(off), sum + off, count + 1);
            }
        }
        // FreeType rounds each point to 1/64 of a pixel first; ours are told in 1/256.
        assert!(worst <= 24 && sum <= 4 * count, "{} {letter}: worst {worst}, {sum} over {count} pixels", w[1]);
        seen += 1;
    }
    assert_eq!(seen, 28);
}

#[test]
fn lines_are_set_as_harfbuzz_sets_them() {
    let mut shapers: BTreeMap<&str, shape::Shaper> = NAMES.iter().map(|&n| (n, shape::Shaper::new(font(n)))).collect();
    let mut seen = 0;
    for line in std::fs::read_to_string("tests/data/fonts/reference.txt").unwrap().lines().filter_map(|l| l.strip_prefix("line ")) {
        let (name, rest) = line.split_once(' ').unwrap();
        let (text, theirs) = rest.split_once(" -> ").unwrap();
        let mut pen = 0;
        let mut ours = String::new();
        for p in shapers.get_mut(name).unwrap().shape(&chars(text)) { ours += &format!("{}:{}:{} ", p.glyph, pen + p.x, p.y); pen += p.advance; }
        assert_eq!(ours + &format!("={pen}"), theirs, "{name}: {text}");
        seen += 1;
    }
    assert_eq!(seen, 35);
}

#[test]
fn letters_go_with_what_stands_beside_them() {
    let mut serif = shape::Shaper::new(font("PTSerif-Regular"));
    // Where each glyph begins, and how many there are.
    let mut at = |text: &str| serif.shape(&chars(text)).iter().map(|p| p.at).collect::<Vec<_>>();
    // Two letters become one glyph, a sign that is not seen keeps them apart, and a soft hyphen does not.
    assert_eq!(at("fix"), [0, 2]);
    assert_eq!(at("f\u{200C}ix"), [0, 2, 3]);
    assert_eq!(at("f\u{AD}ix"), [0, 3]);
    let mut wide = |text: &str| serif.shape(&chars(text)).iter().map(|p| p.advance).sum::<i32>();
    assert!(wide("AV") < wide("A") + wide("V") && wide("ГУДОК, т.") < "ГУДОК, т.".chars().map(|c| wide(&c.to_string())).sum());
    // Another script begins another run, and both keep their places in the text.
    let both = serif.shape(&chars("Tokyo Уже"));
    assert_eq!(both.iter().map(|p| p.at).collect::<Vec<_>>(), (0..9).collect::<Vec<_>>());
    // This font has no places for accents: one stands over the middle of its letter, and takes no room.
    let [a, accent] = serif.shape(&chars("а\u{301}"))[..] else { panic!() };
    assert_eq!((accent.advance, a.at, accent.at), (0, 0, 1));
    let f = font("PTSerif-Regular");
    let (letter, mark) = (f.bounds(a.glyph).unwrap(), f.bounds(accent.glyph).unwrap());
    let middle = a.advance + accent.x + (mark[0] + mark[2]) / 2;
    assert!((middle - (letter[0] + letter[2]) / 2).abs() <= 1, "{middle} {letter:?} {mark:?}");
    assert!(mark[1] > letter[3], "over the letter: {mark:?} {letter:?}");
    // The one with a fixed width has it for every letter.
    let mut mono = shape::Shaper::new(font("PTMono-Regular"));
    assert!(mono.shape(&chars("fi, AV Ж.")).iter().all(|p| p.advance == 600));
    assert_eq!(mono.shape(&chars("")), []);
}

#[test]
fn marks_stand_on_their_own_letters() {
    // Four glyphs: none, A, B, and an accent that is a mark by the font's word.
    let map = [words(&[0, 1, 3, 10, 0, 12, 12, 0]), [40u32, 0, 2, 0x41, 0x42, 1, 0x301, 0x301, 3].iter().flat_map(|n| n.to_be_bytes()).collect()].concat();
    let classes = words(&[1, 0, 12, 0, 0, 0, /**/ 2, 2, 1, 2, 1, 3, 3, 3]);
    // The accent's (0, 500) goes to (250, 700) of A and (300, 650) of B, or to (0, 800) of an accent before it.
    let letters = words(&[1, 12, 18, 1, 26, 38, /**/ 1, 1, 3, /**/ 1, 2, 1, 2, /**/ 1, 0, 6, 1, 0, 500, /**/ 2, 6, 12, 1, 250, 700, 1, 300, 650]);
    let marks = words(&[1, 12, 18, 1, 24, 36, /**/ 1, 1, 3, /**/ 1, 1, 3, /**/ 1, 0, 6, 1, 0, 500, /**/ 1, 4, 1, 0, 800]);
    // The second rule says that it passes over letters; that does not put an accent on that of the letter before.
    let rule = |kind, flags, table: &[u8]| [words(&[kind, flags, 1, 8]), table.to_vec()].concat();
    let (letters, marks) = (rule(4, 0, &letters), rule(6, 6, &marks));
    let list = [words(&[2, 6, 6 + letters.len() as i32]), letters, marks].concat();
    let tag = |t: &[u8; 4], at: i32| [t.to_vec(), words(&[at])].concat();
    let scripts = [words(&[1]), tag(b"DFLT", 8), words(&[4, 0, /**/ 0, 0xFFFF, 2, 0, 1])].concat();
    let features = [words(&[2]), tag(b"mark", 14), tag(b"mkmk", 20), words(&[0, 1, 0, /**/ 0, 1, 1])].concat();
    let rules = [words(&[1, 0, 10, 10 + scripts.len() as i32, 10 + (scripts.len() + features.len()) as i32]), scripts, features, list].concat();
    let mut tables = frame(&[500, 500, 600, 0]);
    tables.extend([(b"loca", words(&[0; 5])), (b"glyf", vec![]), (b"cmap", map), (b"GDEF", classes), (b"GPOS", rules)]);
    let mut shaper = shape::Shaper::new(Font::new(file(0x10000, &tables), 0).unwrap());
    let placed: Vec<_> = shaper.shape(&chars("A\u{301}\u{301}B\u{301}")).iter().map(|p| (p.glyph, p.advance, p.x, p.y)).collect();
    assert_eq!(placed, [(1, 500, 0, 0), (3, 0, -250, 200), (3, 0, -250, 500), (2, 600, 0, 0), (3, 0, -300, 150)]);
}

/// What an outline is told as, in units; halves and quarters stay to be seen.
#[derive(Default)]
struct Told(String);
impl Told { fn say(&mut self, what: &str, n: &[i32]) { self.0 += what; for (i, &n) in n.iter().enumerate() { self.0 += &format!("{}{}", if i == 0 { "" } else { " " }, n as f64 / UNIT as f64); } self.0 += "; "; } }
impl Pen for Told {
    fn move_to(&mut self, x: i32, y: i32) { self.say("M", &[x, y]); }
    fn line_to(&mut self, x: i32, y: i32) { self.say("L", &[x, y]); }
    fn quad_to(&mut self, x1: i32, y1: i32, x: i32, y: i32) { self.say("Q", &[x1, y1, x, y]); }
    fn curve_to(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, x: i32, y: i32) { self.say("C", &[x1, y1, x2, y2, x, y]); }
    fn close(&mut self) { self.0 += "Z; "; }
}

// The parts of an OpenType file put together, each told by its name.
fn file(kind: u32, tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = [&kind.to_be_bytes()[..], &(tables.len() as u16).to_be_bytes(), &[0; 6]].concat();
    let mut at = out.len() + 16 * tables.len();
    for (tag, data) in tables { out.extend([&tag[..], &[0; 4], &(at as u32).to_be_bytes(), &(data.len() as u32).to_be_bytes()].concat()); at += data.len(); }
    for (_, data) in tables { out.extend(data); }
    out
}
fn words(n: &[i32]) -> Vec<u8> { n.iter().flat_map(|&n| (n as u16).to_be_bytes()).collect() }
// `head`, `maxp`, `hhea` and `hmtx` of a font with these glyphs' widths.
fn frame(widths: &[i32]) -> Vec<(&'static [u8; 4], Vec<u8>)> {
    let mut head = vec![0; 54];
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    let mut hhea = vec![0; 36];
    hhea[34..36].copy_from_slice(&(widths.len() as u16).to_be_bytes());
    vec![(b"head", head), (b"maxp", words(&[0, 0x5000, widths.len() as i32])), (b"hhea", hhea), (b"hmtx", widths.iter().flat_map(|&w| words(&[w, 0])).collect())]
}

fn list(parts: &[Vec<u8>]) -> Vec<u8> {
    if parts.is_empty() { return vec![0, 0]; }
    let mut out = words(&[parts.len() as i32]);
    out.push(2);
    let mut at = 1;
    out.extend(words(&[at]));
    for p in parts { at += p.len() as i32; out.extend(words(&[at])); }
    out.extend(parts.concat());
    out
}
// A program in numbers and names, as the format's note writes them.
fn program(text: &str) -> Vec<u8> {
    let names = [("hstem", 1), ("vstem", 3), ("vmoveto", 4), ("rlineto", 5), ("hlineto", 6), ("vlineto", 7), ("rrcurveto", 8), ("callsubr", 10), ("return", 11), ("endchar", 14), ("hstemhm", 18), ("hintmask", 19), ("rmoveto", 21), ("hmoveto", 22), ("vstemhm", 23),
        ("rcurveline", 24), ("rlinecurve", 25), ("vvcurveto", 26), ("hhcurveto", 27), ("callgsubr", 29), ("vhcurveto", 30), ("hvcurveto", 31)];
    let twos = [("and", 3), ("not", 5), ("abs", 9), ("add", 10), ("sub", 11), ("div", 12), ("neg", 14), ("eq", 15), ("drop", 18), ("put", 20), ("get", 21), ("ifelse", 22), ("mul", 24), ("sqrt", 26), ("dup", 27), ("exch", 28), ("index", 29), ("roll", 30), ("hflex", 34), ("flex", 35), ("hflex1", 36), ("flex1", 37)];
    text.split_whitespace().flat_map(|w| {
        if let Some(mask) = w.strip_prefix('#') { return vec![u8::from_str_radix(mask, 2).unwrap()]; }
        if let Some(n) = names.iter().find(|n| n.0 == w) { return vec![n.1]; }
        if let Some(n) = twos.iter().find(|n| n.0 == w) { return vec![12, n.1]; }
        if w.contains('.') { return [vec![255], ((w.parse::<f64>().unwrap() * 65536.0) as i32).to_be_bytes().to_vec()].concat(); }
        match w.parse::<i32>().unwrap() { n @ -107..=107 => vec![(n + 139) as u8], n @ 108..=1131 => vec![((n - 108) / 256 + 247) as u8, ((n - 108) % 256) as u8], n => [vec![28], words(&[n])].concat() }
    }).collect()
}
// A font of cubic curves out of its glyphs' programs, and the parts they call; its glyphs' names are those from `first` on.
fn cubic(glyphs: &[&str], own: &[&str], common: &[&str], first: i32) -> Vec<u8> {
    let list_of = |t: &[&str]| list(&t.iter().map(|t| program(t)).collect::<Vec<_>>());
    let long = |n: usize, op: &[u8]| [&[29][..], &(n as i32).to_be_bytes(), op].concat();
    let (head, names, strings, common, shapes) = (vec![1, 0, 4, 2], list(&[b"T".to_vec()]), list(&[]), list_of(common), list_of(glyphs));
    let private = long(6, &[19]);
    let mut top = Vec::new();
    // The dictionary's length does not depend on what is in it.
    for _ in 0..2 {
        let at = head.len() + names.len() + list(&[top.clone()]).len() + strings.len() + common.len();
        let at = if top.is_empty() { at + 23 } else { at };
        let (set, private_at) = (at + shapes.len(), at + shapes.len() + 4);
        top = [long(at, &[17]), long(set, &[15]), long(private.len(), &[]), long(private_at, &[18])].concat();
    }
    // Names one after another, from the first on; then the glyphs' own dictionary and parts.
    let set = [vec![1], words(&[first]), vec![glyphs.len() as u8 - 2]].concat();
    let table = [head, names, list(&[top]), strings, common, shapes, set, private, list_of(own)].concat();
    let mut tables = frame(&vec![500; glyphs.len()]);
    tables.push((b"CFF ", table));
    file(0x4F54544F, &tables)
}
fn told(data: Vec<u8>, glyph: u16) -> (bool, String) { let f = Font::new(data, 0).unwrap(); let mut told = Told::default(); (f.outline(glyph, &mut told), told.0.trim_end().to_string()) }

#[test]
fn cubic_curves_run_as_their_notes_say() {
    let one = |text: &str| { let (good, told) = told(cubic(&["endchar", text], &["10 20 rlineto return", "30 hlineto endchar"], &["5 -5 rlineto return"], 34), 1); assert!(good, "{text}"); told };
    // A width before the first operator is not a place, hints draw nothing, and a mask has a bit for each hint.
    assert_eq!(one("77 100 200 rmoveto 50 hlineto endchar"), "M100 200; L150 200; Z;");
    assert_eq!(one("77 10 20 hstemhm 30 40 50 60 hintmask #10000000 7 vmoveto 1 2 3 4 rlineto endchar"), "M0 7; L1 9; L4 13; Z;");
    assert_eq!(one("5 hmoveto 1 2 3 hlineto 4 5 vlineto endchar"), "M5 0; L6 0; L6 2; L9 2; L9 6; L14 6; Z;");
    // Curves, and curves with lines after or before them.
    assert_eq!(one("0 hmoveto 1 2 3 4 5 6 rrcurveto endchar"), "M0 0; C1 2 4 6 9 12; Z;");
    assert_eq!(one("0 hmoveto 1 2 3 4 5 6 7 8 rcurveline endchar"), "M0 0; C1 2 4 6 9 12; L16 20; Z;");
    assert_eq!(one("0 hmoveto 7 8 1 2 3 4 5 6 rlinecurve endchar"), "M0 0; L7 8; C8 10 11 14 16 20; Z;");
    // Curves that begin and end along the axes, with a number more for the one that leans.
    assert_eq!(one("0 hmoveto 9 1 2 3 4 hhcurveto endchar"), "M0 0; C1 9 3 12 7 12; Z;");
    assert_eq!(one("0 hmoveto 9 1 2 3 4 vvcurveto endchar"), "M0 0; C9 1 11 4 11 8; Z;");
    assert_eq!(one("0 hmoveto 1 2 3 4 5 6 7 8 9 hvcurveto endchar"), "M0 0; C1 0 3 3 3 7; C3 12 9 19 17 28; Z;");
    assert_eq!(one("0 hmoveto 1 2 3 4 5 vhcurveto endchar"), "M0 0; C0 1 2 4 6 9; Z;");
    // Flat curves: the ends of each come back to the line they left.
    assert_eq!(one("0 hmoveto 1 2 3 4 5 6 7 hflex endchar"), "M0 0; C1 0 3 3 7 3; C12 3 18 0 25 0; Z;");
    assert_eq!(one("0 hmoveto 1 2 3 4 5 6 7 8 9 10 11 12 50 flex endchar"), "M0 0; C1 2 4 6 9 12; C16 20 25 30 36 42; Z;");
    assert_eq!(one("0 hmoveto 1 2 3 4 5 6 7 8 9 hflex1 endchar"), "M0 0; C1 2 4 6 9 6; C15 6 22 14 31 0; Z;");
    assert_eq!(one("0 hmoveto 10 1 10 1 10 1 10 1 10 1 9 flex1 endchar"), "M0 0; C10 1 20 2 30 3; C40 4 50 5 59 0; Z;");
    // Parts of its own and common ones, by numbers less 107; the second ends the glyph too.
    assert_eq!(one("0 hmoveto -107 callsubr -107 callgsubr -106 callsubr 99 hlineto"), "M0 0; L10 20; L15 15; L45 15; Z;");
    // Sums, and numbers with fractions.
    assert_eq!(one("0 hmoveto 1.5 0.25 rlineto 7 2 div 3 4 mul rlineto 1 2 3 3 1 roll drop sub 5 rlineto 9 sqrt 2 3 exch 1 index add add add 8 0 put 0 get neg rlineto endchar"),
        "M0 0; L1.5 0.25; L5 12.25; L7 17.25; L18 9.25; Z;");
}

#[test]
fn a_glyph_may_be_two_glyphs() {
    // The names 34 and on are A, B, C…; by the standard encoding A is 65 and B is 66.
    let two = cubic(&["endchar", "1 hmoveto 10 hlineto endchar", "2 hmoveto 20 vlineto endchar", "30 40 65 66 endchar"], &[], &[], 34);
    assert_eq!(told(two, 3), (true, "M1 0; L11 0; Z; M32 40; L32 60; Z;".to_string()));
    // One that names itself ends, and draws nothing more.
    assert_eq!(told(cubic(&["endchar", "30 40 65 65 endchar"], &[], &[], 34), 1), (true, String::new()));
}

#[test]
fn points_off_the_line_make_curves() {
    // Four contours: one with points between two off the line, one that begins off it, one of such points alone, one point.
    let flags = [1, 1, 0, 0, 1, /**/ 0, 1, 1, /**/ 0, 0, 0, 0, /**/ 1];
    let (xs, ys) = ([0, 10, 10, -10, -10, 0, 20, -10, 10, 10, -10, -10, 0], [0, 0, 10, 0, -10, 10, 0, 10, 0, 0, 10, 0, 0]);
    let glyph = [words(&[4, 0, 0, 0, 0, 4, 7, 11, 12, 0]), flags.to_vec(), words(&xs), words(&ys)].concat();
    // The second is the first turned by half (2.14), moved by 100 and -5; the third is the first twice, point 2 of the second on point 1.
    let turned = words(&[-1, 0, 0, 0, 0, 0x83, 1, 100, -5, 0, 0x2000, 0xE000u16 as i32, 0]);
    let onto = [words(&[-1, 0, 0, 0, 0, 0x22, 1]), vec![0, 0], words(&[0, 1]), vec![1, 2]].concat();
    // The fourth is made of itself; the last two are the first, and say they begin 5 from the left where the measures say
    // 0, but one takes the measures of its part.
    let first = |flags| words(&[-1, 5, 0, 0, 0, flags, 1, 0]);
    let parts = [vec![], glyph, turned, onto, words(&[-1, 0, 0, 0, 0, 2, 4, 0]), first(0x002), first(0x202)];
    let mut loca = vec![0];
    let mut glyf = Vec::new();
    for p in &parts { glyf.extend(p); if glyf.len() % 2 == 1 { glyf.push(0); } loca.push(glyf.len() as i32 / 2); }
    let mut tables = frame(&[500; 7]);
    tables.extend([(b"loca", words(&loca)), (b"glyf", glyf)]);
    let data = file(0x10000, &tables);
    let (good, first) = told(data.clone(), 1);
    assert!(good);
    let lines: Vec<&str> = first.split("Z; ").map(|l| l.trim_end_matches("Z;").trim_end()).collect();
    assert_eq!(lines, ["M0 0; L10 0; Q20 10 15 10; Q10 10 0 0;", "M20 10; L10 20; Q0 10 20 10;", "M15 25; Q20 20 25 20; Q30 20 25 25; Q20 30 15 30; Q10 30 15 25;"][..].iter().map(|s| s.to_string()).collect::<Vec<_>>());
    // (x, y) becomes (100 - y / 2, x / 2 - 5), as the four numbers say.
    let (good, turned) = told(data.clone(), 2);
    assert!(good && turned.starts_with("M100 -5; L100 0; Q95 5 95 2.5; Q95 0 100 -5; Z;"), "{turned}");
    let (good, twice) = told(data.clone(), 3);
    assert!(good && twice.starts_with(&format!("{first} M-10 -10; L0 -10; Q10 0 5 0;")), "{twice}");
    let (moved, own) = (told(data.clone(), 5), told(data.clone(), 6));
    assert!(moved.1.starts_with("M-5 0; L5 0; Q15 10 10 10;") && own == (true, first.clone()), "{moved:?} {own:?}");
    // A glyph made of itself is refused, and one that is empty draws nothing.
    assert_eq!((told(data.clone(), 4).0, told(data, 0)), (false, (true, String::new())));
}

#[test]
fn a_shape_covers_what_it_covers() {
    let rule = |points: &[&[(i32, i32)]], rule: Rule| {
        // Pixels of 64 parts, y down: the outline is told y up.
        let mut r = Raster::new(Scale { x: 1 << 16, y: 1 << 16, left: 0, top: 0 });
        for p in points { r.move_to(p[0].0 * 64, -p[0].1 * 64); for p in &p[1..] { r.line_to(p.0 * 64, -p.1 * 64); } r.close(); }
        r.fill(100, 100, rule)
    };
    let box_ = |a: i32, b: i32| [(a, a), (b, a), (b, b), (a, b)];
    // Two and a half pixels by as many, from a quarter in: exact parts at the edges and the corners.
    let m = rule(&[&box_(16, 176)], Rule::NonZero).unwrap();
    assert_eq!((m.left, m.top, m.width, m.height), (0, 0, 3, 3));
    assert_eq!(m.cover, [144, 192, 144, 192, 255, 192, 144, 192, 144]);
    // A box in a box the same way round is full, the other way round or by odd turns it is a hole.
    let (whole, inner) = (box_(0, 192), box_(64, 128));
    let turned: Vec<_> = inner.iter().rev().copied().collect();
    let middle = |r: Option<Mask>| r.unwrap().cover[4];
    assert_eq!((middle(rule(&[&whole, &inner], Rule::NonZero)), middle(rule(&[&whole, &turned], Rule::NonZero)), middle(rule(&[&whole, &inner], Rule::EvenOdd))), (255, 0, 0));
    // Half of a pixel under a slanted edge, left of the zero too; nothing drawn is empty, and too large is refused.
    let m = rule(&[&[(-64, 0), (0, 64), (-64, 64)]], Rule::NonZero).unwrap();
    assert_eq!((m.left, m.cover), (-1, vec![128]));
    assert_eq!((rule(&[], Rule::NonZero), rule(&[&box_(0, 64 * 101)], Rule::NonZero)), (Some(Mask::default()), None));
    // The area of a circle of cubic curves, 40 pixels across.
    let mut r = Raster::new(Scale { x: 1 << 16, y: 1 << 16, left: 0, top: 0 });
    let (one, near) = (20 * 64 * 64, 45243); // 20 × 0.5523 pixels
    r.move_to(one, 0);
    for (a, b, c) in [((one, near), (near, one), (0, one)), ((-near, one), (-one, near), (-one, 0)), ((-one, -near), (-near, -one), (0, -one)), ((near, -one), (one, -near), (one, 0))] { r.curve_to(a.0, a.1, b.0, b.1, c.0, c.1); }
    r.close();
    let area = r.fill(100, 100, Rule::NonZero).unwrap().cover.iter().map(|&c| c as f64).sum::<f64>() / 255.0;
    assert!((area - 1256.6).abs() < 3.0, "{area}");
}

#[test]
fn small_letters_stand_on_whole_pixels() {
    let f = font("PTSerif-Regular");
    let x = f.glyph('x').unwrap();
    for size in 12..40 {
        let scale = Scale::new(size * 64, f.units()).fitted(500);
        assert_eq!((scale.up(500) + 2) % 64 / 4, 0, "{size}");
        // The top row of an x is as dark as its foot.
        let m = mask(&f, x, scale);
        let row = |y: usize| m.cover[y * m.width..][..m.width].iter().map(|&c| c as i32).max().unwrap();
        assert!(row(0) > 150 && row(m.height - 1) > 150 && m.top == -(m.height as i32), "{size}: {} {}", row(0), row(m.height - 1));
    }
}

#[test]
fn files_that_are_no_fonts_are_told() {
    let whole = bytes("PTSerif-Regular");
    let open = |data: Vec<u8>| Font::new(data, 0).err();
    assert_eq!((open(vec![]), open(b"plain text".to_vec())), (Some(Bad::NotAFont), Some(Bad::NotAFont)));
    assert_eq!((open(b"wOFF and more".to_vec()), open(b"wOF2 and more".to_vec())), (Some(Bad::Unknown("a font packed for the web (WOFF)")), Some(Bad::Unknown("a font packed for the web (WOFF2)"))));
    assert_eq!((open(whole[..4].to_vec()), open(whole[..200].to_vec())), (Some(Bad::Cut("its list of tables")), Some(Bad::Cut("head"))));
    assert_eq!((Font::count(&whole), Font::new(whole, 1).err()), (1, Some(Bad::NotAFont)));
}

#[test]
fn broken_fonts_end() {
    let mut seed = 88172645463325252u64;
    let mut next = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize };
    let cubic = cubic(&["endchar", "77 10 20 hstemhm 30 40 50 60 hintmask #10000000 7 vmoveto 1 2 3 4 rlineto -107 callsubr", "0 hmoveto 1 2 3 4 5 6 7 8 9 10 11 12 50 flex -107 callgsubr endchar", "30 40 65 66 endchar"], &["1 2 3 4 5 6 rrcurveto endchar"], &["5 hlineto return"], 34);
    let mut opened = 0;
    for whole in NAMES.iter().map(|n| bytes(n)).chain([cubic]) {
        let tables: Vec<(usize, usize)> = (0..whole[5] as usize).map(|i| { let n = |a: usize| u32::from_be_bytes(whole[12 + 16 * i + a..][..4].try_into().unwrap()) as usize; (n(8), n(12)) }).collect();
        for _ in 0..150 {
            let mut data = whole.clone();
            for _ in 0..1 + next(10) {
                let (at, len) = tables[next(tables.len())];
                let place = match next(4) { 0 => next(12 + 16 * tables.len()), 1 => at + next(len.min(64)), 2 => at + next(len.min(2000)), _ => at + next(len) };
                data[place] = match next(4) { 0 => 0, 1 => 255, 2 => 128, _ => next(256) as u8 };
            }
            if next(8) == 0 { data.truncate(next(whole.len())); }
            let Ok(f) = Font::new(data, 0) else { continue };
            opened += 1;
            let _ = (f.measures(), f.style());
            for _ in 0..20 {
                let mut r = Raster::new(Scale::new([700, 2000, 1 << 20][next(3)], f.units()));
                f.outline(next(f.glyphs() as usize + 1) as u16, &mut r);
                if let Some(m) = r.fill(600, 600, Rule::EvenOdd) { assert_eq!(m.cover.len(), m.width * m.height); }
            }
            let mut shaper = shape::Shaper::new(f);
            for text in ["fficient AVATAR To. 1/2 e\u{301}\u{323} fi\u{301}l", "За\u{301}мок ГУДОК т. д. «Уже»"] {
                let text = chars(text);
                let placed = shaper.shape(&text);
                assert!(placed.len() <= text.len() * 4 + 64 && placed.iter().all(|p| p.at < text.len()));
            }
        }
    }
    assert!(opened > 500, "{opened}");
}
