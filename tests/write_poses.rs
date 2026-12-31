//! Pictures that are shown otherwise than their files have them (000-APP-0386), for tests/write_screen_host.rs: stretched, cut, mirrored
//! and turned; the words for it, the dialog and the handles, the screen, and what each kind of file keeps.
use super::*;
use super::pictured::{opened, parts, poses, saved, stands, widths, with, words};
use crate::desk::pictures::Shelf;
use crate::pose::{turned, Pose};
use crate::site::{Across, Down, Site, Wrap};

const OWN: Pose = Pose { cut: [0; 4], high: 1000, mirrored: false, turn: 0 };
/// Its four quarters, and what is under it.
const QUARTERS: [u32; 4] = [RED, GREEN, BLUE, YELLOW];
const RED: u32 = 0xE01010;
const GREEN: u32 = 0x10B010;
const BLUE: u32 = 0x1010E0;
const YELLOW: u32 = 0xE0D010;
const UNDER: u32 = 0xFFFFFF;

/// A picture of 40 by 20 dots, 100 of them to an inch across and 50 down if it says so.
fn quarters(says: bool) -> Vec<u8> {
    let (mut packer, mut packed) = (crate::deflate::Deflate::new(), vec![0x78, 0x9C]);
    for y in 0..20 {
        let row: Vec<u8> = core::iter::once(0).chain((0..40).flat_map(|x| QUARTERS[usize::from(x >= 20) + 2 * usize::from(y >= 10)].to_be_bytes()[1..].to_vec())).collect();
        packer.write(&row, &mut packed);
    }
    packer.finish(&mut packed);
    packed.extend([0; 4]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut part = |name: &[u8; 4], data: &[u8]| { out.extend((data.len() as u32).to_be_bytes()); out.extend(name); out.extend(data); out.extend([0; 4]); };
    part(b"IHDR", &[0, 0, 0, 40, 0, 0, 0, 20, 8, 2, 0, 0, 0]);
    if says { part(b"pHYs", &[&3937u32.to_be_bytes()[..], &1969u32.to_be_bytes(), &[1]].concat()); }
    part(b"IDAT", &packed);
    part(b"IEND", &[]);
    out
}
fn beside(path: &str, most: usize) -> Option<Vec<u8>> {
    let mut bytes = match path { "ram:q.png" => quarters(false), "ram:said.png" => quarters(true), "ram:lines.svg" => b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\"/>".to_vec(), _ => return None };
    bytes.truncate(most);
    Some(bytes)
}
fn begun(text: &str) -> Screen { let mut s = open(text); (s.load, s.root) = (beside, "ram:".into()); s }
fn front(text: &str) -> String { format!("---\nwrite: 2\n---\n\n{text}\n") }
fn now(document: &Document) -> Vec<(u8, Option<Site>, Pose)> { widths(document).into_iter().zip(stands(document)).zip(poses(document)).map(|((width, site), pose)| (width, site, pose)).collect() }
/// Puts the cursor before the first picture.
fn before(s: &mut Screen) { let at = s.editor.document.paragraphs[0].rich.text.find(OBJECT).unwrap(); s.editor.go(Place { paragraph: 0, at }, false); }
fn posed(s: &mut Screen, to: (u8, Option<Site>, Pose)) {
    before(s);
    let Some(Thing::Image { from, words, title, .. }) = s.editor.image().and_then(|(_, id)| s.editor.document.get(id)).cloned() else { panic!() };
    s.editor.set_image(Thing::Image { from, words, title, width: to.0, site: to.1, pose: to.2 }).unwrap();
}

/// Some of all that a picture can be.
const POSES: [Pose; 12] = [
    Pose { high: 1750, ..OWN }, Pose { high: 333, ..OWN }, Pose { mirrored: true, ..OWN }, Pose { turn: 900, ..OWN }, Pose { turn: 1800, ..OWN }, Pose { turn: 2700, mirrored: true, ..OWN },
    Pose { cut: [250, 0, 0, 0], ..OWN }, Pose { cut: [100, 200, 300, 50], ..OWN }, Pose { cut: [-200, -100, 0, 500], ..OWN }, Pose { turn: 300, ..OWN }, Pose { turn: 3155, high: 640, cut: [0, 250, 0, 250], mirrored: true }, Pose { turn: 1049, high: 2000, cut: [0, 0, 500, 0], mirrored: false },
];

/// What is said behind a picture in a Markdown text, and what is none of that.
#[test]
fn words_say_how_a_picture_is_shown() {
    let says = "One ![a](q.png){width=40% stretch=87.5% cut=10,5,0,2.5% mirrored turn=12.5deg} two ![b](q.png){align=right turn=90deg} three ![c](q.png){cut=-10,0,-100,0%} four ![d](q.png){mirrored} five ![e](q.png)";
    let s = open(&front(says));
    let all = [(40, None, Pose { high: 875, cut: [100, 50, 0, 25], mirrored: true, turn: 125 }), (0, Some(Site::RIGHT), Pose { turn: 900, ..OWN }), (0, None, Pose { cut: [-100, 0, -1000, 0], ..OWN }), (0, None, Pose { mirrored: true, ..OWN }), (0, None, OWN)];
    assert_eq!(now(&s.editor.document), all);
    assert!(text(&s).contains(says), "{}", text(&s));
    // Each of them needs the first lines that a file of our own has.
    for (width, site, pose) in all {
        let mut s = open("One ![a](q.png) two");
        posed(&mut s, (width, site, pose));
        let told = text(&s);
        assert_eq!(told.starts_with("---\nwrite: 2\n---\n"), (width, site, pose) != (0, None, OWN), "{told}");
        assert_eq!(now(&open(&told).editor.document), [(width, site, pose)]);
        // What was not saved comes back with it.
        let packed = crate::packed::pack(&s.editor.document, Place { paragraph: 0, at: 0 });
        assert_eq!(now(&crate::packed::unpack(&packed).unwrap().0), [(width, site, pose)]);
    }
    for wrong in ["turn=360deg", "turn=90", "turn=-5deg", "stretch=0.9%", "stretch=6001%", "stretch=50", "cut=1,2,3%", "cut=60,0,50,0%", "cut=0,0,0,0", "cut=-501,0,0,0%", "mirrored=yes", "unmirrored"] {
        let said = format!("One ![a](q.png){{{wrong}}} two");
        let s = open(&front(&said));
        assert_eq!((now(&s.editor.document), s.editor.document.paragraphs[0].text().to_string()), (vec![(0, None, OWN)], format!("One {OBJECT}{{{wrong}}} two")), "{wrong}");
    }
}

/// How large it is, turned to any side.
#[test]
fn a_turned_picture_has_room() {
    for turn in 0..3600u16 {
        let (sin, cos) = Pose { turn, ..OWN }.sines();
        let (exact, near) = ((f64::from(turn) / 10.0).to_radians(), |a: f32, b: f64| (f64::from(a) - b).abs() < 2e-6);
        assert!(near(sin, exact.sin()) && near(cos, exact.cos()), "{turn}: {sin} {cos}");
    }
    let of = |turn| Pose { turn, ..OWN };
    assert_eq!([0, 900, 1800, 2700].map(|turn| (of(turn).around((40.0, 20.0)), of(turn).corner((40.0, 20.0)))), [((40.0, 20.0), (0.0, 0.0)), ((20.0, 40.0), (20.0, 0.0)), ((40.0, 20.0), (40.0, 20.0)), ((20.0, 40.0), (0.0, 40.0))]);
    let (wide, high) = of(300).around((40.0, 20.0));
    assert!((wide - 44.641).abs() < 0.001 && (high - 37.32).abs() < 0.001, "{wide} {high}");
    assert_eq!([-90.0, 450.04, 720.0, -0.04, 359.96, 1e30].map(turned), [2700, 900, 0, 0, 0, turned(1e6)]);
    assert_eq!(Pose { cut: [500, 250, 0, 0], high: 2000, ..OWN }.shown((40, 20)), (30.0, 20.0));
    // As near to its own height as a dot, or as half a hundredth, is its own.
    let high = |sides, dots| OWN.heightened(sides, dots).high;
    assert_eq!([high((1.0, 0.5), Some((40, 20))), high((1.0, 0.51), Some((40, 20))), high((1.0, 0.52), Some((40, 20))), high((10.0, 5.02), Some((40, 20))), high((10.0, 5.1), Some((40, 20))), high((1.0, 90.0), Some((40, 20))), high((1.0, 0.7), None), high((0.0, 1.0), Some((40, 20)))], [1000, 1000, 1040, 1000, 1020, 60_000, 1000, 1000]);
}

/// The dots of the screen: each quarter of the picture where it is to be, and what is under it where nothing of it is.
#[test]
fn the_screen_shows_it_so() {
    let document = open("![](q.png)").editor.document;
    let mut shelf = Shelf::new(beside, "ram:".into());
    assert_eq!(shelf.sizes(&document)("q.png"), Some((40, 20)));
    let mut seen = |pose: Pose, own: [i32; 2]| {
        let (wide, high) = pose.around((own[0] as f32, own[1] as f32));
        let (wide, high) = (wide.round() as i32, high.round() as i32);
        let mut dots = vec![UNDER; 200 * 200];
        assert!(shelf.draw(&mut faces::Dots { dots: &mut dots, width: 200, height: 200 }, &document, "q.png", (10, 7, wide, high), (&pose, own), UNDER));
        // Nothing is drawn beside its room.
        assert!((0..200 * 200).all(|at| dots[at] == UNDER || (10..10 + wide).contains(&(at as i32 % 200)) && (7..7 + high).contains(&(at as i32 / 200))), "{pose:?}");
        // By how far a place is from its middle, before it is turned.
        move |across: f32, down: f32| {
            let known = |dot: u32| QUARTERS.into_iter().chain([UNDER]).find(|own| [16, 8, 0].iter().all(|n| (own >> n & 255).abs_diff(dot >> n & 255) < 3)).unwrap_or(dot);
            let ((sin, cos), (a, b)) = (pose.sines(), (across * own[0] as f32, down * own[1] as f32));
            known(dots[(7.0 + high as f32 / 2.0 + a * sin + b * cos) as usize * 200 + (10.0 + wide as f32 / 2.0 + a * cos - b * sin) as usize])
        }
    };
    let four = |dot: &dyn Fn(f32, f32) -> u32| [dot(-0.25, -0.25), dot(0.25, -0.25), dot(-0.25, 0.25), dot(0.25, 0.25)];
    for own in [[80, 40], [80, 120], [20, 10], [13, 60]] {
        for turn in [0, 900, 1800, 2700, 1, 128, 450, 2005, 3599] {
            assert_eq!(four(&seen(Pose { turn, ..OWN }, own)), QUARTERS, "{own:?} {turn}");
            assert_eq!(four(&seen(Pose { turn, mirrored: true, ..OWN }, own)), [GREEN, RED, YELLOW, BLUE], "{own:?} {turn}");
            assert_eq!(four(&seen(Pose { turn, cut: [500, 0, 0, 0], ..OWN }, own)), [BLUE, YELLOW, BLUE, YELLOW], "{own:?} {turn}");
            assert_eq!(four(&seen(Pose { turn, cut: [0, 500, 0, 0], mirrored: true, ..OWN }, own)), [RED, RED, BLUE, BLUE], "{own:?} {turn}");
            // Room at its left as wide as it is itself, and below it.
            if own[0] < 80 { continue; }
            let dot = seen(Pose { turn, cut: [0, 0, -1000, -1000], ..OWN }, own);
            assert_eq!([dot(-0.25, -0.25), dot(0.125, -0.375), dot(0.375, -0.375), dot(0.125, -0.125), dot(-0.25, 0.25), dot(0.25, 0.25)], [UNDER, RED, GREEN, BLUE, UNDER, UNDER], "{own:?} {turn}");
        }
    }
    // Turned by a quarter as the hand of a clock goes, its left is above.
    let mut of = |pose: Pose| { let mut dots = vec![UNDER; 40 * 40]; shelf.draw(&mut faces::Dots { dots: &mut dots, width: 40, height: 40 }, &document, "q.png", (0, 0, 40, 40), (&pose, [40, 40]), UNDER); [(10, 10), (30, 10), (10, 30), (30, 30)].map(|(x, y)| dots[y * 40 + x]) };
    assert_eq!([0, 900, 1800, 2700].map(|turn| of(Pose { turn, ..OWN })), [QUARTERS, [BLUE, RED, YELLOW, GREEN], [YELLOW, BLUE, GREEN, RED], [GREEN, YELLOW, RED, BLUE]]);
    assert_eq!(of(Pose { turn: 900, mirrored: true, ..OWN }), [YELLOW, GREEN, BLUE, RED]);
}

/// On its page it takes the room that it needs so, and no more than there is.
#[test]
fn a_page_has_room_for_it() {
    // Its box as it is on the page, and its own sides, in dots of the picture.
    let frame = |says: &str| {
        let mut s = begun(&front(&format!("![a](q.png){says} and words")));
        (s.canvas, s.window) = (true, true);
        sheets(&mut s, 100, 50);
        let from = Place { paragraph: 0, at: 0 };
        s.editor.go(from, false);
        s.editor.select(from, Place { at: OBJECT.len_utf8(), ..from });
        let chosen = s.desk.as_mut().unwrap().chosen(&s.editor).unwrap();
        let dots = |n: i32| (f64::from(n) / f64::from(crate::pages::POINT) * 4.0 / 3.0).round() as i32;
        (dots(chosen.frame[2]), dots(chosen.frame[3]), chosen.sides)
    };
    assert_eq!(frame(""), (40, 20, false));
    assert_eq!(frame("{stretch=300%}"), (40, 60, true));
    assert_eq!(frame("{turn=90deg}"), (20, 40, false));
    assert_eq!(frame("{turn=30deg stretch=100% }"), (45, 37, false));
    assert_eq!(frame("{cut=50,25,0,0%}"), (30, 10, false));
    // The text is 624 dots wide.
    assert_eq!(frame("{width=50%}"), (312, 156, true));
    assert_eq!(frame("{width=50% cut=0,50,0,0%}"), (312, 312, true));
    assert_eq!(frame("{width=50% turn=270deg}"), (156, 312, false));
    // No higher than a page, whatever is said, and wider no more than the text.
    let (wide, high, _) = frame("{width=100% stretch=6000%}");
    assert!(wide < 34 && high > 900 && high < 972, "{wide} {high}");
    let (wide, high, _) = frame("{width=100% stretch=200% turn=45deg}");
    assert!((623..=624).contains(&wide) && (wide - high).abs() <= 1, "{wide} {high}");
}

/// Each kind of file keeps all of it, and gives it to the other.
#[test]
fn files_keep_how_a_picture_is_shown() {
    let anywhere = |across, down, wrap| Some(Site { across, down, wrap });
    let places = [None, Some(Site::LEFT), Some(Site::RIGHT), anywhere(Across::At(300), Down::Lower(125), Wrap::Both), anywhere(Across::Middle, Down::Sheet(800), Wrap::Behind), None];
    for (nth, pose) in POSES.into_iter().chain([OWN]).enumerate() {
        for (width, name) in [(0, "q.png"), (30, "said.png"), (0, "said.png"), (45, "q.png")] {
            let site = places[(nth + usize::from(width)) % places.len()];
            let mut s = begun(&format!("One ![a]({name}) two"));
            posed(&mut s, (width, site, pose));
            let want = [(width, site, pose)];
            let (odt, docx) = (saved(&mut s, "a.odt"), saved(&mut begun(&{ let mut s = begun(&format!("One ![a]({name}) two")); posed(&mut s, want[0]); text(&s) }), "a.docx"));
            assert_eq!(now(&opened(&odt, "ram:a.odt").editor.document), want, "{name} {width}: {}", words(&odt, "content.xml"));
            assert_eq!(now(&opened(&docx, "ram:a.docx").editor.document), want, "{name} {width}: {}", words(&docx, "word/document.xml"));
            // LibreOffice cuts the corners off a turned one that has no style.
            assert!(pose.turn == 0 || words(&odt, "content.xml").split("<draw:frame ").nth(1).unwrap().split('>').next().unwrap().contains("draw:style-name="));
            // From one into the other, back again, and into a text.
            let mut other = opened(&odt, "ram:a.odt");
            let other = saved(&mut other, "b.docx");
            assert_eq!(now(&opened(&other, "ram:b.docx").editor.document), want, "{name} {width}");
            let mut last = opened(&other, "ram:b.docx");
            let last = saved(&mut last, "c.odt");
            assert_eq!(now(&opened(&last, "ram:c.odt").editor.document), want, "{name} {width}");
            assert_eq!(parts(&last).len(), 1);
        }
    }
}

/// One that is shown otherwise now is said so in its file, and what the file says beside that stays; the others are as they were.
#[test]
fn a_picture_is_turned_in_its_file() {
    let anywhere = Some(Site { across: Across::At(300), down: Down::Sheet(725), wrap: Wrap::Left });
    let mut s = begun(&front("One ![a](q.png){width=30%} two ![b](said.png){turn=33deg cut=10,0,0,0% from-left=20mm} three ![c](q.png){stretch=50% mirrored}."));
    let odt = saved(&mut s, "a.odt");
    let docx = saved(&mut opened(&odt, "ram:a.odt"), "a.docx");
    for (name, mut file) in [("a.odt", odt), ("a.docx", docx)] {
        let path = format!("ram:{name}");
        let inside = if name == "a.odt" { "content.xml" } else { "word/document.xml" };
        let of = |file: &[u8]| { let (text, [from, to]) = (words(file, inside), if name == "a.odt" { ["<draw:frame", "</draw:frame>"] } else { ["<w:drawing", "</w:drawing>"] }); text.match_indices(from).map(|(at, _)| String::from(&text[at..at + text[at..].find(to).unwrap()])).collect::<Vec<_>>() };
        // What only the file knows of it.
        file = if name == "a.odt" { with(&file, inside, &|text| text.replacen("<draw:frame ", "<draw:frame draw:name=\"Mine\" ", 1)) } else { with(&file, inside, &|text| text.replacen("<a:prstGeom prst=\"rect\">", "<a:prstGeom prst=\"ellipse\">", 1)) };
        let own = if name == "a.odt" { "draw:name=\"Mine\"" } else { "prst=\"ellipse\"" };
        let first = now(&opened(&file, &path).editor.document);
        let mut wanted = first.clone();
        for (nth, pose) in POSES.into_iter().chain([OWN]).enumerate() {
            for site in [None, anywhere] {
                let mut s = opened(&file, &path);
                let was = of(&file);
                wanted[0] = ([30, 0, 0, 55][nth % 4], site, pose);
                posed(&mut s, wanted[0]);
                assert!(matches!(press(&mut s, f(4)), Outcome::Save { .. }), "{}", s.status());
                file = s.bytes().to_vec();
                s.saved(Ok(file.len()));
                assert_eq!(now(&opened(&file, &path).editor.document), wanted, "{name} {:?}: {}", wanted[0], of(&file)[0]);
                assert_eq!(of(&file)[1..], was[1..], "{name} {pose:?}");
                assert!(of(&file)[0].contains(own), "{name} {:?}: {}", wanted[0], of(&file)[0]);
                // Another word leaves all of it.
                let mut s = opened(&file, &path);
                s.key(key(KEY_END, MOD_CTRL));
                typed(&mut s, " more");
                press(&mut s, f(4));
                assert_eq!(of(s.bytes()), of(&file));
            }
        }
    }
}

/// What other programs write of it.
#[test]
fn files_of_others_say_it_so() {
    let mut s = begun(&front("One ![a](said.png){width=30%} two"));
    let odt = saved(&mut s, "a.odt");
    let docx = saved(&mut opened(&odt, "ram:a.odt"), "a.docx");
    let read = |file: &[u8], name: &str| { let all = now(&opened(file, name).editor.document); assert_eq!(all.len(), 1); all[0].2 };
    // The newer way of Word: a turn in sixty thousandths of a degree, sides in thousandths of a hundredth or in hundredths.
    let newer = |xfrm: &str, cut: &str| read(&with(&docx, "word/document.xml", &|text| { assert!(text.contains("<a:xfrm>") && text.contains("<a:stretch>")); text.replace("<a:xfrm>", &format!("<a:xfrm{xfrm}>")).replace("<a:stretch>", &format!("{cut}<a:stretch>")) }), "ram:a.docx");
    let bare = OWN.high;
    for (xfrm, cut, pose) in [
        (" rot=\"5400000\"", "", Pose { turn: 900, ..OWN }), (" rot=\"-4500000\"", "", Pose { turn: 2850, ..OWN }), (" rot=\"773341\"", "", Pose { turn: 129, ..OWN }), (" flipH=\"1\"", "", Pose { mirrored: true, ..OWN }), (" flipV=\"true\"", "", Pose { mirrored: true, turn: 1800, ..OWN }),
        (" rot=\"600000\" flipH=\"1\" flipV=\"1\"", "", Pose { turn: 1900, ..OWN }), ("", "<a:srcRect/>", OWN), ("", "<a:srcRect l=\"10000\" t=\"-18462\" r=\"4912.16291820521\" b=\"0\"/>", Pose { cut: [-185, 49, 0, 100], ..OWN }), ("", "<a:srcRect l=\"12.5%\" b=\"50%\"/>", Pose { cut: [0, 0, 500, 125], ..OWN }), ("", "<a:srcRect l=\"60000\" r=\"60000\"/>", OWN),
    ] { assert_eq!(Pose { high: bare, ..newer(xfrm, cut) }, pose, "{xfrm} {cut}"); }
    // The older one: parts of 65536, and a turn in degrees or in such parts.
    let older = |style: &str, data: &str| read(&with(&docx, "word/document.xml", &|text| {
        let (from, to) = (text.find("<w:drawing>").unwrap(), text.find("</w:drawing>").unwrap() + 12);
        let id = text[from..to].split("r:embed=\"").nth(1).unwrap().split('"').next().unwrap();
        format!("{}<w:pict><v:shape id=\"x\" style=\"width:100pt;{}{style}\"><v:imagedata r:id=\"{id}\"{data}/></v:shape></w:pict>{}", text[..from].replacen("<w:document ", "<w:document xmlns:v=\"urn:schemas-microsoft-com:vml\" ", 1), if style.contains("height") { "" } else { "height:50pt" }, &text[to..])
    }), "ram:a.docx");
    for (style, data, pose) in [("", "", OWN), (";rotation:90", "", Pose { turn: 900, ..OWN }), (";rotation:-15", "", Pose { turn: 3450, ..OWN }), (";rotation:2949120fd", "", Pose { turn: 450, ..OWN }), (";flip:x", "", Pose { mirrored: true, ..OWN }), (";flip:y", "", Pose { mirrored: true, turn: 1800, ..OWN }), (";flip:x y", "", Pose { turn: 1800, ..OWN }),
        ("", " croptop=\"6554f\" cropleft=\".25\" cropright=\"-6554f\"", Pose { cut: [100, -100, 0, 250], ..OWN })] { assert_eq!(Pose { high: bare, ..older(style, data) }, pose, "{style} {data}"); }
    assert_eq!([older("", "").high, older("height:75pt", "").high, older("", " cropright=\"32768f\"").high], [1000, 1500, 500]);
    // An .odt file: a turn against the hand of a clock, around the corner; what is cut in lengths of the picture's own, .4 by .4 inches here.
    let frame = |own: &str, says: &str| {
        let file = with(&odt, "content.xml", &|text| {
            assert!(text.contains("<office:automatic-styles/>") && text.contains(" style:rel-width=\"30%\" style:rel-height=\"scale\""));
            text.replace("<office:automatic-styles/>", &format!("<office:automatic-styles><style:style style:name=\"F2\" style:family=\"graphic\"><style:graphic-properties {says}/></style:style></office:automatic-styles>"))
                .replace(" style:rel-width=\"30%\" style:rel-height=\"scale\"", "").replace("<draw:frame ", &format!("<draw:frame draw:style-name=\"F2\" {own} "))
        });
        now(&opened(&file, "ram:a.odt").editor.document)[0]
    };
    for (own, says, pose) in [("", "style:mirror=\"horizontal\"", Pose { mirrored: true, ..OWN }), ("", "style:mirror=\"vertical\"", Pose { mirrored: true, turn: 1800, ..OWN }), ("", "style:mirror=\"vertical horizontal\"", Pose { turn: 1800, ..OWN }), ("", "style:mirror=\"none\"", OWN),
        ("draw:transform=\"skewX (-6.7E-017) rotate (-0.225845605208067) translate (0.2in 0.3in)\"", "", Pose { turn: 129, ..OWN }), ("draw:transform=\"rotate (0.785398163397448) translate (0in -0.338194444444444in)\"", "", Pose { turn: 3150, ..OWN }),
        ("", "fo:clip=\"rect(0.04in, 0.1in, 0in, -0.2in)\"", Pose { cut: [100, 250, 0, -500], ..OWN }), ("", "fo:clip=\"rect(1mm 0mm 0mm 0mm)\"", Pose { cut: [98, 0, 0, 0], ..OWN }), ("", "fo:clip=\"auto\"", OWN)] {
        assert_eq!(Pose { high: OWN.high, ..frame(own, says).2 }, pose, "{own} {says}");
    }
    // Where all of it is, as LibreOffice wrote it of one 2.365 by .7913 inches that Word had 1.4722 inches below its paragraph.
    let (_, site, _) = with_sides(&odt, "draw:transform=\"rotate (-1.30899693899575) translate (2.24097222222222in 0.622916666666667in)\"");
    let Some(Site { across: Across::At(across), down: Down::Lower(down), .. }) = site else { panic!("{site:?}") };
    assert!((across - 375).abs() <= 1 && (down - 158).abs() <= 1, "{across} {down}");
}
fn with_sides(odt: &[u8], own: &str) -> (u8, Option<Site>, Pose) {
    let file = with(odt, "content.xml", &|text| {
        let at = text.find("<draw:frame ").unwrap();
        let end = at + text[at..].find('>').unwrap();
        format!("{}<draw:frame draw:style-name=\"F2\" text:anchor-type=\"char\" svg:width=\"2.365in\" svg:height=\"0.7913in\" {own}{}", text[..at].replace("<office:automatic-styles/>", "<office:automatic-styles><style:style style:name=\"F2\" style:family=\"graphic\"><style:graphic-properties style:horizontal-pos=\"from-left\" style:horizontal-rel=\"paragraph\" style:vertical-pos=\"from-top\" style:vertical-rel=\"paragraph\" style:wrap=\"parallel\"/></style:style></office:automatic-styles>"), &text[end..])
    });
    now(&opened(&file, "ram:a.odt").editor.document)[0]
}

/// A web page shows it so where the picture is there, and says the rest beside it; pages of others say how high theirs are.
#[test]
fn a_web_page_shows_it_so() {
    for (nth, pose) in POSES.into_iter().enumerate() {
        for (width, site) in [(0, None), (40, None), (40, Some(Site::RIGHT)), (0, Some(Site { across: Across::At(200), down: Down::Lower(50), wrap: Wrap::Both }))] {
            for from in ["q.png", "none.png"] {
                let mut s = begun(&format!("One ![a]({from} \"T\") two"));
                posed(&mut s, (width, site, pose));
                let page = String::from_utf8(saved(&mut s, "a.html")).unwrap();
                let mut again = begun(&page);
                again.load = beside;
                assert_eq!(now(&again.editor.document), [(width, site, pose)], "{nth}: {page}");
                assert_eq!(again.editor.document.paragraphs[0].text(), format!("One {OBJECT} two"));
                let boxed = page.contains("<span style=\"display:inline-block;position:relative;");
                assert_eq!(boxed, from == "q.png" && !pose.plain(), "{page}");
                assert_eq!((page.contains("transform:"), page.contains("clip-path:")), (boxed && (pose.mirrored || pose.turn > 0) || pose == Pose { mirrored: true, high: pose.high, ..OWN }, boxed && pose.cut.iter().any(|side| *side > 0)), "{page}");
            }
        }
    }
    let mut s = begun(&front("![a](q.png){turn=90deg width=40%} ![b](q.png){cut=50,0,0,25% turn=180deg} ![c](q.png){stretch=150%} ![d](lines.svg){stretch=50% width=10%}"));
    let page = String::from_utf8(saved(&mut s, "a.html")).unwrap();
    for part in ["<span style=\"display:inline-block;position:relative;width:20%;aspect-ratio:20/40\"><img src=\"q.png\" alt=\"a\" style=\"position:absolute;max-width:none;width:200%;height:50%;left:-50%;top:25%;transform-origin:50% 50%;transform:rotate(90deg)\" data-write=\"width=40% turn=90deg\" /></span>",
        "width:30px;max-width:100%;aspect-ratio:30/10\"><img src=\"q.png\" alt=\"b\" style=\"position:absolute;max-width:none;width:133.33%;height:200%;left:-33.33%;top:-100%;transform-origin:62.5% 75%;transform:rotate(180deg);clip-path:inset(50% 0% 0% 25%)\"",
        "<img src=\"q.png\" alt=\"c\" style=\"width:40px;aspect-ratio:40/30\" data-write=\"stretch=150%\" />", "<img src=\"lines.svg\" alt=\"d\" style=\"aspect-ratio:40/10;width:10%\" data-write=\"width=10% stretch=50%\" />"] { assert!(page.contains(part), "{part} in {page}"); }
    for (says, shows) in [("width=\"65\" height=\"65\"", (10, 2000)), ("width=65 height=33", (10, 1000)), ("width=\"65\"", (10, 1000)), ("height=\"65\"", (21, 1000)), ("width=\"65\" height=\"65\" style=\"height:auto\"", (10, 1000)), ("style=\"width:1in;height:2in\"", (15, 4000)), ("width=\"50%\" height=\"65\"", (50, 1000)), ("", (0, 1000))] {
        let mut s = Screen::new(Document::default());
        (s.load, s.root) = (beside, "ram:".into());
        opens(&mut s, format!("<html><body><p>One <img src=\"q.png\" {says}> two</p></body></html>").as_bytes(), "ram:a.html");
        assert_eq!(now(&s.editor.document), [(shows.0, None, Pose { high: shows.1, ..OWN })], "{says}");
    }
}

/// The dialog asks for it, and says what it cannot be; the handles in the middle of the sides change one side alone.
#[test]
fn a_dialog_and_the_mouse_change_it() {
    let mut s = begun(&front("One ![a](q.png){width=20%} two"));
    menu(&mut s, "Insert", "Picture: cut it, turn it, its height");
    assert!(s.dialog.is_none() && s.status().contains("Put the cursor before a picture first"), "{}", s.status());
    before(&mut s);
    let answers = |s: &mut Screen, answers: &[(usize, &str)]| {
        menu(s, "Insert", "Picture: cut it, turn it, its height");
        assert!(s.status().contains(" DIALOG=FORM"), "{}", s.status());
        let mut at = 0;
        for &(field, answer) in answers { while at < field { press(s, KEY_DOWN); at += 1; } if answer != " " { for _ in 0..40 { press(s, KEY_BACKSPACE); } } typed(s, answer); }
        press(s, KEY_ENTER);
    };
    let is = |s: &Screen| poses(&s.editor.document)[0];
    // An answer that changes nothing is nothing done.
    answers(&mut s, &[]);
    assert!(!s.editor.modified() && s.dialog.is_none());
    answers(&mut s, &[(0, "150 %"), (1, "10 5"), (2, "-15,5"), (3, " ")]);
    assert_eq!(is(&s), Pose { high: 1500, cut: [100, 50, 100, 50], turn: 3445, mirrored: true });
    assert!(s.status().contains("picture q.png of 20%, 150% high, cut, mirrored, turned by 344.5°") && widths(&s.editor.document) == [20], "{}", s.status());
    menu(&mut s, "Insert", "Picture: cut it, turn it, its height");
    for words in ["Picture: cut, turned", "150", "10, 5, 10, 5", "344.5", "[x] Mirrored: its left is at the right"] { has(&mut s, words); }
    press(&mut s, KEY_ESC);
    answers(&mut s, &[(0, ""), (1, "0,0,12.5,-3"), (2, "370"), (3, " ")]);
    assert_eq!(is(&s), Pose { cut: [0, 0, 125, -30], turn: 100, ..OWN });
    for (field, answer, why) in [(0, "0", "the height is 1 to 6000 %"), (0, "x", "the height is 1 to 6000 %"), (1, "1 2 3", "one, two or four numbers"), (1, "50", "one, two or four numbers"), (2, "north", "the turn is a number of degrees")] {
        answers(&mut s, &[(field, answer)]);
        has(&mut s, why);
        press(&mut s, KEY_ESC);
    }
    // The usual dialog leaves it, and undo gives back what was.
    s.key(key(f(8), MOD_SHIFT));
    press(&mut s, KEY_DOWN);
    typed(&mut s, "bc");
    press(&mut s, KEY_ENTER);
    assert_eq!(is(&s), Pose { cut: [0, 0, 125, -30], turn: 100, ..OWN });
    s.key(letter('u', MOD_CTRL));
    s.key(letter('u', MOD_CTRL));
    assert_eq!(is(&s).high, 1500);

    let mut s = Screen::new(Document::default());
    (s.load, s.canvas, s.window, s.root) = (beside, true, true, "ram:".into());
    opens(&mut s, front("One ![a](q.png){width=30%} two\n\nthree").as_bytes(), "ram:a.md");
    sheets(&mut s, 100, 50);
    let (_, top, _, _) = s.area_dots();
    let top = top + s.ruler();
    let mouse = |s: &mut Screen, (x, y): (i32, i32), buttons: u8| s.pointer_dot((x as usize, y as usize + top), buttons, 0, 0);
    // From where to where it is, by its handles.
    let corners = |s: &mut Screen| {
        let (editor, desk) = (&s.editor, s.desk.as_mut().unwrap());
        let on: Vec<(i32, i32)> = (0..600).flat_map(|y| (0..1100).step_by(3).map(move |x| (x, y))).filter(|&(x, y)| desk.picture_at(editor, x, y).is_some()).collect();
        [on.iter().map(|at| at.0).min().unwrap(), on.iter().map(|at| at.1).min().unwrap(), on.iter().map(|at| at.0).max().unwrap(), on.iter().map(|at| at.1).max().unwrap()]
    };
    let [left, up, right, low] = corners(&mut s);
    mouse(&mut s, ((left + right) / 2, (up + low) / 2), POINTER_LEFT);
    mouse(&mut s, ((left + right) / 2, (up + low) / 2), 0);
    let whole = sheets(&mut s, 100, 50).0;
    // Down by as much as it is high, then to the right by half of its width.
    let drawn = |s: &mut Screen, from: (i32, i32), by: (i32, i32)| {
        let steps = s.editor.steps().0;
        mouse(s, from, POINTER_LEFT);
        mouse(s, (from.0 + by.0, from.1 + by.1), POINTER_LEFT);
        assert!(s.editor.steps().0 == steps && s.status().contains("% high"), "{}", s.status());
        sheets(s, 100, 50);
        mouse(s, (from.0 + by.0, from.1 + by.1), 0);
        assert_eq!(s.editor.steps().0, steps + 1);
        sheets(s, 100, 50);
        (widths(&s.editor.document)[0], poses(&s.editor.document)[0].high)
    };
    let (width, high) = drawn(&mut s, ((left + right) / 2, low), (3, low - up));
    assert!(width == 30 && (1950..2050).contains(&high), "{width} {high}");
    assert_ne!(whole, sheets(&mut s, 100, 50).0);
    let [left, up, right, low] = corners(&mut s);
    let (width, now) = drawn(&mut s, (right, (up + low) / 2), ((right - left) / 2, -4));
    assert!((44..=46).contains(&width) && (i32::from(now) - i32::from(high) * 30 / i32::from(width)).abs() < 12, "{width} {now}");
    let after = corners(&mut s);
    assert!((after[3] - after[1] - low + up).abs() <= 2, "{after:?} {low} {up}");
    // One that is turned has none of them, and its corners make it larger as they did.
    let turned = Pose { turn: 200, ..OWN };
    let id = s.editor.image().unwrap().1;
    let Some(Thing::Image { from, words, title, site, .. }) = s.editor.document.get(id).cloned() else { panic!() };
    s.editor.set_image(Thing::Image { from, words, title, width: 30, site, pose: turned }).unwrap();
    sheets(&mut s, 100, 50);
    let desk = s.desk.as_mut().unwrap();
    let chosen = desk.chosen(&s.editor).unwrap();
    assert!(!chosen.sides && desk.sized(&chosen, 0, false) == 30, "{}", desk.sized(&chosen, 0, false));
    let double = desk.sides_of(&chosen, 60);
    assert!((double[0] - 2 * chosen.frame[2]).abs() < 8 && (double[1] - 2 * chosen.frame[3]).abs() < 8);
}
