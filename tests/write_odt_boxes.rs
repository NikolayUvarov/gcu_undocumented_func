//! Boxes with words of their own in `.odt` files (000-APP-0383): frames that are read, left as they are, and written.
use super::*;
use crate::attributes::boxing;
use crate::boxes::Boxed;

/// The styles of a file as LibreOffice has them: that of all frames, and one of a frame, which says more.
fn file(more: &str, body: &str) -> Vec<u8> {
    let bytes = holding(body);
    let style = format!("<office:automatic-styles><style:style style:name=\"fr1\" style:family=\"graphic\" style:parent-style-name=\"Boxes\"><style:graphic-properties {more}/></style:style>");
    let content = part(&bytes, "content.xml").replace("<office:automatic-styles/>", "<office:automatic-styles></office:automatic-styles>").replacen("<office:automatic-styles>", &style, 1);
    let styles = part(&bytes, "styles.xml").replace("</office:styles>", "<style:style style:name=\"Boxes\" style:family=\"graphic\"><style:graphic-properties fo:padding=\"1.5mm\" fo:border=\"0.06pt solid #000000\" style:wrap=\"parallel\" style:horizontal-pos=\"center\" style:horizontal-rel=\"paragraph\" style:vertical-pos=\"top\" style:vertical-rel=\"paragraph\"/></style:style></office:styles>");
    assert!(content.contains("\"fr1\"") && styles.contains("\"Boxes\""));
    with(&bytes, &[("content.xml", &content), ("styles.xml", &styles)])
}
fn frame(own: &str, body: &str, words: &str) -> String { format!("<draw:frame draw:style-name=\"fr1\" draw:name=\"Frame1\" text:anchor-type=\"char\" {own}><draw:text-box{body}>{words}</draw:text-box><svg:desc>why</svg:desc></draw:frame>") }
fn around(drawn: &str) -> String { format!("<text:p>one{drawn} two</text:p><text:p>three</text:p>") }
fn boxes(document: &Document) -> Vec<String> { document.things.iter().filter_map(|thing| match thing { Thing::Box(one) => Some(boxing(one)), _ => None }).collect() }
fn words(document: &Document) -> Vec<&str> { document.paragraphs.iter().map(Paragraph::text).collect() }
fn made(document: &Document) -> office::Written { let written = odt::write(document, None, NONE, NOWHERE).unwrap(); assert_eq!(written.lost, None); written }
fn content(document: &Document) -> String { part(&made(document).bytes, "content.xml") }
fn told(written: &office::Written) -> Vec<&str> { written.left.iter().map(|(what, _)| what.as_str()).collect() }
/// How the boxes of a document stand and look that was written, and how they do now.
pub fn standing(document: &Document, again: &Document) -> Vec<(Boxed, Boxed)> {
    let fitted = odt::fitted(document);
    let signs = |of: &Document| -> Vec<Id> { of.paragraphs.iter().flat_map(|p| p.rich.runs.iter().map(|run| run.look.object)).filter(|id| matches!(of.get(*id), Some(Thing::Box(_)))).collect() };
    let (was, now) = (signs(&fitted.document), signs(again));
    assert_eq!(was.len(), now.len());
    was.iter().zip(now).map(|(was, now)| (Boxed { name: String::new(), ..fitted.looks[was].clone() }, match again.get(now) { Some(Thing::Box(one)) => Boxed { name: String::new(), ..one.clone() }, _ => unreachable!() })).collect()
}

#[test]
fn a_box_is_read_with_its_place_and_its_look() {
    let says = |more: &str, own: &str, body: &str| { let document = opened(&file(more, &around(&frame(own, body, "<text:p>aside</text:p>")))).unwrap(); assert_eq!(words(&document), ["one\u{FFFC} two", "three", "aside"]); boxes(&document).join("; ") };
    let wide = "svg:width=\"50mm\"";
    // What its style says, and the one that is made from.
    assert_eq!(says("", wide, ""), "align=center width=50mm lines=0.125pt,#000000 room=1.5,1.5,1.5,1.5mm");
    let bare = "fo:border=\"none\" fo:padding-left=\"1.9mm\" fo:padding-right=\"1.9mm\" fo:padding-top=\"1.1mm\" fo:padding-bottom=\"1.1mm\"";
    for (more, own, body, stands) in [
        ("draw:fill=\"solid\" draw:fill-color=\"#fff2cc\" fo:background-color=\"#ffffff\"", "", "", "align=center width=50mm background=#fff2cc"),
        ("fo:background-color=\"#c00000\"", "", "", "align=center width=50mm background=#c00000"),
        ("fo:background-color=\"#ff0000\" style:background-transparency=\"50%\"", "", "", "align=center width=50mm background=#ff8080"),
        ("draw:fill=\"none\" fo:background-color=\"#c00000\"", "", "", "align=center width=50mm"),
        ("draw:fill=\"solid\" draw:fill-color=\"#0000ff\" draw:opacity=\"0%\"", "", "", "align=center width=50mm"),
        ("draw:textarea-vertical-align=\"middle\"", "svg:height=\"20mm\"", "", "align=center width=50mm height=exactly-20mm stands=middle"),
        ("draw:textarea-vertical-align=\"bottom\"", "svg:height=\"20mm\"", " fo:min-height=\"30mm\"", "align=center width=50mm height=30mm stands=bottom"),
        // Lower than any words is no height, and neither is a part of something.
        ("", "", " fo:min-height=\"0.5mm\"", "align=center width=50mm"),
        ("", "", " fo:min-height=\"20%\"", "align=center width=50mm"),
        ("style:horizontal-pos=\"from-left\" style:vertical-pos=\"from-top\" style:wrap=\"none\"", "svg:x=\"10mm\" svg:y=\"-2mm\"", "", "from-left=10mm lower=-2mm wrap=apart width=50mm"),
        ("style:horizontal-pos=\"right\" style:vertical-pos=\"from-top\" style:vertical-rel=\"page\" style:wrap=\"run-through\" style:run-through=\"background\"", "svg:y=\"80mm\"", "", "align=right from-top=80mm wrap=behind width=50mm"),
    ] {
        let more = format!("{bare} {more}");
        let got = says(&more, &format!("{wide} {own}"), body);
        let stands = if stands.contains("lines") { String::from(stands) } else { format!("{stands} lines=none") };
        let sorted = |text: &str| { let mut all: Vec<String> = text.split(' ').map(String::from).collect(); all.sort(); all };
        assert_eq!(sorted(&got), sorted(&stands), "{more} {own} {body}: {got}");
    }
    // At the end of the sheet's height it stands by the least height of its words, if no other is told.
    let low = says(&format!("{bare} style:vertical-pos=\"bottom\" style:vertical-rel=\"page\""), wide, " fo:min-height=\"40mm\"");
    assert!(low.contains(&format!("from-top={}mm", (paper::Paper::default().high - 400) / 10)), "{low}");
    // Without a width of its own: the least one that is told, or a part of the text's.
    assert!(says(bare, "", " fo:min-width=\"33mm\"").contains(" width=33mm"));
    let part = says(bare, "style:rel-width=\"50%\"", "");
    let half = (paper::Paper::default().text() * 254.0 / 2.0 + 0.5) as u16;
    assert!(part.contains(&format!(" width={}mm", paper::millimetres(half))), "{part}");
    // LibreOffice says beside it how wide it was; what no box can be was never laid out.
    assert_eq!(says(bare, "style:rel-width=\"50%\" svg:width=\"0.0161in\"", ""), part);
    assert!(says(bare, "style:rel-width=\"50%\" svg:width=\"41mm\"", "").contains(" width=41mm"));
}

/// A frame among the words, one without words of its own or with more than these, one whose words go on in another one, and one in
/// another one or in a note is kept as it is.
#[test]
fn other_frames_stay_as_they_are() {
    let one = frame("svg:width=\"50mm\"", "", "<text:p>aside</text:p>");
    for other in [
        one.replace("\"char\"", "\"as-char\""), one.replace("<text:p>aside</text:p></draw:text-box>", "<text:p>aside</text:p></draw:text-box><draw:image xlink:href=\"Pictures/x.png\"/>"),
        one.replace("<draw:text-box>", "<draw:text-box draw:chain-next-name=\"Frame2\">"), one.replace("svg:width", "draw:transform=\"rotate(0.5)\" svg:width"), one.replace("<draw:text-box><text:p>aside</text:p></draw:text-box>", "<draw:text-box/>"),
        format!("<text:note text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body><text:p>{one}</text:p></text:note-body></text:note>"),
    ] {
        let bytes = file("", &around(&other));
        let document = opened(&bytes).unwrap();
        assert!(boxes(&document).is_empty() && document.things.iter().any(|thing| matches!(thing, Thing::Kept(kept) if kept.file.contains("Frame1"))), "{other}");
        assert_eq!(content(&document), part(&bytes, "content.xml"));
    }
    let document = opened(&file("", &around(&frame("svg:width=\"50mm\"", "", &format!("<text:p>a{one}</text:p>"))))).unwrap();
    assert_eq!((boxes(&document).len(), words(&document)), (1, vec!["one\u{FFFC} two", "three", "a\u{FFFC}"]));
    // One that leads somewhere is a box, and its sign a link, as with pictures.
    let document = opened(&file("", &around(&format!("<draw:a xlink:href=\"http://a.b\">{one}</draw:a>")))).unwrap();
    assert!(boxes(&document).len() == 1 && document.paragraphs[0].rich.runs.iter().any(|run| run.look.object != 0 && run.look.link != 0));
}

#[test]
fn a_box_is_left_as_it_is_and_changed() {
    let more = "fo:background-color=\"#ffffee\" fo:border-top=\"2pt solid #c00000\" fo:margin-left=\"3mm\" style:shadow=\"none\"";
    let inside = "<text:p>aside</text:p><text:list><text:list-item><text:p>an item</text:p></text:list-item></text:list><table:table table:name=\"T\"><table:table-column/><table:table-row><table:table-cell><text:p>a cell</text:p></table:table-cell></table:table-row></table:table><text:p/>";
    let drawn = frame("svg:width=\"5cm\" draw:z-index=\"7\"", " fo:min-height=\"1in\" fo:max-height=\"3in\"", inside);
    let bytes = file(more, &around(&drawn));
    let document = opened(&bytes).unwrap();
    assert_eq!(words(&document), ["one\u{FFFC} two", "three", "aside", "an item", "a cell", ""]);
    let written = made(&document);
    assert_eq!((part(&written.bytes, "content.xml"), written.left), (part(&bytes, "content.xml"), Vec::new()));
    // Words of it, and others of the paragraph that calls it: the frame is the one that was there.
    for at in [2, 0] {
        let mut other = document.clone();
        other.paragraphs[at].rich.push("!", Look::default());
        other.paragraphs[at].origin = None;
        let text = content(&other);
        assert!(text.contains(&drawn[..drawn.find("<text:p").unwrap()]) && text.contains("</draw:text-box><svg:desc>why</svg:desc></draw:frame>") && text.contains(if at == 2 { ">aside!</text:p>" } else { " two!</text:p>" }), "{text}");
    }
    // A new look says what is new, and the rest as it was.
    let changed = |change: &dyn Fn(&mut Boxed)| {
        let mut other = document.clone();
        for thing in &mut other.things { if let Thing::Box(one) = thing { change(one); } }
        for paragraph in &mut other.paragraphs { paragraph.origin = None; }
        let written = made(&other);
        for (wanted, got) in standing(&other, &opened(&written.bytes).unwrap()) { assert_eq!(got, wanted); }
        let text = part(&written.bytes, "content.xml");
        let frame = text[text.find("<draw:frame").unwrap()..].split_once("<text:p").unwrap().0.to_string();
        let name = frame.split_once("draw:style-name=\"").unwrap().1.split('"').next().unwrap();
        let style = text.split_once(&format!("style:name=\"{name}\"")).unwrap().1.split_once("</style:style>").unwrap().0.to_string();
        (frame, style)
    };
    let (frame, style) = changed(&|one| one.wide = 400);
    assert!(frame.contains("svg:width=\"40mm\"") && frame.contains("draw:z-index=\"7\"") && frame.contains(" fo:min-height=\"1in\"") && style.contains("fo:margin-left=\"3mm\"") && style.contains("2pt solid #c00000"), "{frame} {style}");
    let (frame, style) = changed(&|one| { one.walls.high = walls::High::Exact(150); one.walls.ground = walls::Ground::Bare; });
    assert!(frame.contains("svg:height=\"15mm\"") && !frame.contains("min-height") && style.contains("draw:fill=\"none\" ") | style.contains("draw:fill=\"none\"/") && style.contains("2pt solid #c00000") && style.contains("style:parent-style-name=\"Boxes\"") && style.contains("fo:margin-left=\"3mm\""), "{frame} {style}");
    let (frame, style) = changed(&|one| { one.site = site::Site { across: site::Across::At(120), down: site::Down::Sheet(900), wrap: site::Wrap::Over }; one.walls.stand = walls::Stand::Bottom; one.walls.high = walls::High::Own; });
    assert!(frame.contains("svg:x=\"0.4724in\"") && frame.contains("svg:y=\"3.5433in\"") && style.contains("style:run-through=\"foreground\"") && style.contains("draw:textarea-vertical-align=\"bottom\"") && style.contains("fo:background-color=\"#ffffee\""), "{frame} {style}");
    let (_, style) = changed(&|one| { one.walls.lines = [walls::Stroke { thick: 8, drawn: walls::Drawn::Double, ink: [0, 0, 255] }; 4]; one.walls.room = [10, 20, 30, 40]; });
    assert!(style.contains("fo:border=\"3pt double #0000ff\"") && style.contains("fo:padding-left=\"4mm\"") && !style.contains("border-top"), "{style}");
}

/// One made here is a frame of the style that LibreOffice has for them: of one without it that makes a drawing, which has less in it.
#[test]
fn a_new_box_is_written() {
    let text = "one[^box-1]{align=right lower=5mm width=60mm line-above=1pt,#000000 line-below=2pt,#c00000 height=10mm} and[^b]{align=left width=30mm} so[^box-1]\n\n[^box-1]: a[^n]\n\n    - b\n\n    ::: table\n    ::: row head\n    ::: cell\n    c\n    :::\n\n[^b]: d\n\n[^n]: note\n";
    let document = blocks::read(&format!("---\nwrite: 2\n---\n\n{text}")).unwrap();
    let written = made(&document);
    assert_eq!(told(&written), ["notes in boxes, whose signs now stand beside the boxes", "second signs of one box"]);
    let again = opened(&written.bytes).unwrap();
    assert_eq!(words(&again)[..4], ["one\u{FFFC}\u{FFFC} and\u{FFFC} so", "a", "b", "c"]);
    assert_eq!(boxes(&again), ["align=right lower=5mm width=60mm line-above=1pt,#000000 line-below=2pt,#c00000 height=10mm", "align=left width=30mm"]);
    let (content, styles) = (part(&written.bytes, "content.xml"), part(&written.bytes, "styles.xml"));
    assert!(content.matches("style:parent-style-name=\"Frame\"").count() == 2 && styles.contains("<style:style style:name=\"Frame\" style:family=\"graphic\">"), "{content}");
    // A drawing with words has the line of a drawing; it gets a table: it becomes such a frame, and looks as it did.
    let bytes = file("draw:fill=\"solid\" draw:fill-color=\"#ddeeff\" draw:stroke=\"solid\" svg:stroke-width=\"1pt\" svg:stroke-color=\"#c00000\"", &around(&frame("svg:width=\"50mm\" svg:height=\"30mm\"", "", "<text:p>aside</text:p>")));
    let other = opened(&with(&bytes, &[("content.xml", &part(&bytes, "content.xml").replace(" style:parent-style-name=\"Boxes\"", ""))])).unwrap();
    assert_eq!(boxes(&other), ["align=left wrap=apart width=50mm lines=1pt,#c00000 background=#ddeeff height=exactly-30mm room=0,0,0,0mm"]);
    let mut editor = Editor::new(other);
    editor.go(Place { paragraph: 2, at: 5 }, false);
    editor.insert_table(1, 1, false).unwrap();
    let other = editor.document;
    assert!(other.paragraphs[2..].iter().any(|p| matches!(p.within[..], [Frame::Box(_), Frame::Cell(_)])));
    let written = made(&other);
    assert_eq!(boxes(&opened(&written.bytes).unwrap()), boxes(&other));
    assert!(part(&written.bytes, "content.xml").contains("style:parent-style-name=\"Frame\""));
}

/// The numbers of captions in boxes are counted where these stand, as LibreOffice does it.
#[test]
fn captions_in_boxes_are_counted() {
    let number = |is: u32| format!("Figure <text:sequence text:ref-name=\"refFigure{is}\" text:name=\"Figure\" text:formula=\"ooow:Figure+1\" style:num-format=\"1\">{is}</text:sequence>");
    let bytes = file("", &format!("<text:sequence-decls><text:sequence-decl text:display-outline-level=\"0\" text:name=\"Figure\"/></text:sequence-decls><text:p>{}</text:p><text:p>x{}{}</text:p><text:p>{}</text:p>", number(1), frame("svg:width=\"50mm\"", "", &format!("<text:p>{}</text:p>", number(2))), number(3), number(4)));
    let mut document = opened(&bytes).unwrap();
    let numbers = |document: &Document| document.paragraphs.iter().flat_map(|p| p.rich.spans().filter_map(|(_, look)| match document.get(look.object) { Some(Thing::Nth { is, .. }) => Some(*is), _ => None })).collect::<Vec<_>>();
    assert_eq!((boxes(&document).len(), numbers(&document)), (1, vec![1, 3, 4, 2]));
    assert_eq!(content(&document), part(&bytes, "content.xml"));
    document.paragraphs.remove(0);
    refers::followed(&mut document);
    assert_eq!(numbers(&document), [2, 3, 1]);
    let text = content(&document);
    let shows: Vec<&str> = text.split("<text:sequence ").skip(1).map(|rest| rest.split_once('>').unwrap().1.split('<').next().unwrap()).collect();
    assert_eq!(shows, ["1", "2", "3"], "{text}");
    // One in a frame that is kept is no number of ours: then none of them is.
    let kept = part(&bytes, "content.xml").replace("text:anchor-type=\"char\"", "text:anchor-type=\"as-char\"");
    assert_eq!(numbers(&opened(&with(&bytes, &[("content.xml", &kept)])).unwrap()), []);
}

/// What was done to words in a box and to those that call it is in the file, and comes back.
#[test]
fn changes_in_boxes_are_written() {
    let text = "one [two[^box-1]{align=right width=60mm} three]{.insertion author=\"Ann\" date=\"2026-12-31T10:00:00\"} four\n\n[^box-1]: a [b]{.deletion author=\"Bob\" date=\"2026-12-31T11:00:00\"} [c]{.insertion author=\"Bob\" date=\"2026-12-31T12:00:00\"} d\n";
    let document = blocks::read(&format!("---\nwrite: 2\n---\n\n{text}")).unwrap();
    let written = made(&document);
    let again = opened(&written.bytes).unwrap();
    let spoken = |line: &str| line.split_once("] ").unwrap().1.to_string();
    assert!(told(&written).is_empty() && all(&again)[0].contains("\"two\" +Ann | \"\u{FFFC}\" +Ann Box("), "{:?}", all(&again));
    assert_eq!(spoken(&all(&again)[1]), "\"a \" | \"b\" -Bob | \" \" | \"c\" +Bob | \" d\"");
    assert_eq!(content(&again), part(&written.bytes, "content.xml"));
}
