//! Boxes with words of their own in `.docx` files (000-APP-0383): read from both ways of drawing, left as they are, and written.
use super::*;
use crate::attributes::boxing;

/// A shape in the newer way of drawing: how it is held, what is said of it, and its paragraphs.
struct Shape<'a> { place: &'a str, wrap: &'a str, form: &'a str, look: &'a str, style: &'a str, body: &'a str, words: &'a str }
const SHAPE: Shape = Shape { place: PLACE, wrap: "<wp:wrapSquare wrapText=\"bothSides\"/>", form: "<a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1800000\" cy=\"720000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>", look: "", style: "", body: ">", words: "<w:p><w:r><w:t>aside</w:t></w:r></w:p>" };
const PLACE: &str = "<wp:positionH relativeFrom=\"column\"><wp:posOffset>360000</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>-36000</wp:posOffset></wp:positionV>";
const FALLBACK: &str = "<mc:Fallback><w:pict><v:shape xmlns:v=\"urn:schemas-microsoft-com:vml\" type=\"#_x0000_t202\"><v:textbox><w:txbxContent><w:p><w:r><w:t>aside, as it was</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></mc:Fallback>";
impl Shape<'_> {
    fn drawn(&self) -> String {
        let Shape { place, wrap, form, look, style, body, words } = self;
        format!("<w:r><w:rPr><w:noProof/></w:rPr><mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" Requires=\"wps\"><w:drawing><wp:anchor distT=\"0\" distB=\"0\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"251659264\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/>{place}<wp:extent cx=\"1800000\" cy=\"720000\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>{wrap}<wp:docPr id=\"7\" name=\"The box\" descr=\"why\"/><wp:cNvGraphicFramePr/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp><wps:cNvSpPr txBox=\"1\"/><wps:spPr bwMode=\"auto\">{form}{look}</wps:spPr>{style}<wps:txbx><w:txbxContent>{words}</w:txbxContent></wps:txbx><wps:bodyPr rot=\"0\" vert=\"horz\" wrap=\"square\"{body}</wps:bodyPr></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice>{FALLBACK}</mc:AlternateContent></w:r>")
    }
}
/// A shape in the older way: its style, what else is said of it, what it has beside its words, and what is said of these.
fn older(style: &str, more: &str, beside: &str, within: &str) -> String {
    format!("<w:r><w:pict xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:w10=\"urn:schemas-microsoft-com:office:word\"><v:shapetype id=\"_x0000_t202\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/></v:shapetype><v:shape id=\"Box\" o:spid=\"_x0000_s1026\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:28.35pt;margin-top:-2.83pt;width:141.73pt;height:56.7pt;z-index:1;{style}\"{more}>{beside}<v:textbox{within}><w:txbxContent><w:p><w:r><w:t>aside</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r>")
}
fn body(drawn: &str) -> String { format!("<w:p><w:r><w:t>one</w:t></w:r>{drawn}<w:r><w:t xml:space=\"preserve\"> two</w:t></w:r></w:p><w:p><w:r><w:t>three</w:t></w:r></w:p>") }
/// How the boxes of a document stand and look, in words.
fn boxes(document: &Document) -> Vec<String> { document.things.iter().filter_map(|thing| match thing { Thing::Box(one) => Some(boxing(one)), _ => None }).collect() }
fn read(drawn: &str) -> Document { opened(&holding(&body(drawn))).unwrap() }
fn says(drawn: &str) -> String { let document = read(drawn); assert_eq!(document.paragraphs.last().unwrap().text(), "aside"); boxes(&document).join("; ") }
fn words(document: &Document) -> Vec<&str> { document.paragraphs.iter().map(Paragraph::text).collect() }
fn content(document: &Document) -> (String, Left) { let written = made(document); assert_eq!(written.lost, None); (part(&written.bytes, "word/document.xml"), written.left) }

#[test]
fn a_box_is_read_with_its_place_and_its_look() {
    let place = "from-left=10mm lower=-1mm width=50mm";
    // Of what nothing is said: no line, no ground, and the room of 2.5 and 1.3 mm.
    assert_eq!(says(&SHAPE.drawn()), format!("{place} lines=none height=exactly-20mm room=1.3,2.5,1.3,2.5mm"));
    let line = "<a:solidFill><a:srgbClr val=\"FFF2CC\"/></a:solidFill><a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"C00000\"/></a:solidFill>";
    for (look, stands) in [
        (format!("{line}</a:ln>"), "lines=1pt,#c00000 background=#fff2cc"),
        (format!("{line}<a:prstDash val=\"sysDot\"/></a:ln>"), "lines=1pt,dotted,#c00000 background=#fff2cc"),
        (format!("{line}<a:prstDash val=\"lgDashDot\"/></a:ln>"), "lines=1pt,dashed,#c00000 background=#fff2cc"),
        (line.replace("w=\"12700\"", "w=\"38100\" cmpd=\"dbl\"") + "</a:ln>", "lines=1pt,double,#c00000 background=#fff2cc"),
        ("<a:noFill/><a:ln><a:noFill/></a:ln>".into(), "lines=none"),
        ("<a:solidFill><a:srgbClr val=\"FF0000\"><a:alpha val=\"50000\"/></a:srgbClr></a:solidFill><a:ln><a:solidFill><a:prstClr val=\"black\"/></a:solidFill></a:ln>".into(), "lines=0.75pt,#000000 background=#ff8080"),
        ("<a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FFFFFF\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst></a:gradFill>".into(), "lines=none background=#7f7fff"),
    ] { assert_eq!(says(&Shape { look: &look, ..SHAPE }.drawn()), format!("{place} {stands} height=exactly-20mm room=1.3,2.5,1.3,2.5mm"), "{look}"); }
    assert_eq!(says(&Shape { body: " lIns=\"0\" tIns=\"36000\" rIns=\"72000\" bIns=\"108000\" anchor=\"ctr\"><a:spAutoFit/>", ..SHAPE }.drawn()), format!("{place} lines=none stands=middle room=1,2,3,0mm"));
    // Where it stands is read as that of a picture is.
    let page = "<wp:positionH relativeFrom=\"margin\"><wp:align>right</wp:align></wp:positionH><wp:positionV relativeFrom=\"page\"><wp:posOffset>1800000</wp:posOffset></wp:positionV>";
    assert!(says(&Shape { place: page, wrap: "<wp:wrapNone/>", ..SHAPE }.drawn()).starts_with("align=right from-top=50mm wrap=over width=50mm "));
    // What its words have of drawings says nothing of it.
    let inner = SHAPE.drawn().replace("360000", "0");
    let document = read(&Shape { words: &format!("<w:p><w:r><w:t>aside</w:t></w:r></w:p><w:p>{inner}</w:p>"), wrap: "<wp:wrapTopAndBottom/>", ..SHAPE }.drawn());
    assert_eq!((words(&document), boxes(&document)), (vec!["one\u{FFFC} two", "three", "aside", "\u{FFFC}"], vec![format!("from-left=10mm lower=-1mm wrap=apart width=50mm lines=none height=exactly-20mm room=1.3,2.5,1.3,2.5mm")]));
}

#[test]
fn the_theme_gives_a_shape_its_colours() {
    let theme = "<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:themeElements><a:clrScheme name=\"x\"><a:dk1><a:sysClr val=\"windowText\" lastClr=\"000000\"/></a:dk1><a:lt1><a:sysClr val=\"window\" lastClr=\"FFFFFF\"/></a:lt1><a:dk2><a:srgbClr val=\"44546A\"/></a:dk2><a:accent1><a:srgbClr val=\"4472C4\"/></a:accent1></a:clrScheme><a:fmtScheme><a:fillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w=\"6350\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:prstDash val=\"solid\"/></a:ln><a:ln w=\"12700\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:prstDash val=\"solid\"/></a:ln></a:lnStyleLst></a:fmtScheme></a:themeElements></a:theme>";
    let read = |shape: &Shape| {
        let bytes = holding(&body(&shape.drawn()));
        let relations = part(&bytes, "word/_rels/document.xml.rels").replace("</Relationships>", "<Relationship Id=\"rIdT\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/></Relationships>");
        let types = part(&bytes, "[Content_Types].xml").replace("</Types>", "<Override PartName=\"/word/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/></Types>");
        let document = opened(&with(&bytes, &[("word/_rels/document.xml.rels", &relations), ("[Content_Types].xml", &types), ("word/theme/theme1.xml", theme)])).unwrap();
        boxes(&document)[0].split_once("width=50mm ").unwrap().1.split_once(" height").unwrap().0.to_string()
    };
    // As Word makes a new shape: the second line of the theme, in the half dark colour of its first accent.
    let style = "<wps:style><a:lnRef idx=\"2\"><a:schemeClr val=\"accent1\"><a:shade val=\"50000\"/></a:schemeClr></a:lnRef><a:fillRef idx=\"1\"><a:schemeClr val=\"accent1\"/></a:fillRef><a:effectRef idx=\"0\"><a:schemeClr val=\"accent1\"/></a:effectRef><a:fontRef idx=\"minor\"><a:schemeClr val=\"lt1\"/></a:fontRef></wps:style>";
    let whole = read(&Shape { style, ..SHAPE });
    assert_eq!(whole, "lines=1pt,#2f528f background=#4472c4");
    // What the shape says itself comes first, and an index of none is nothing.
    assert_eq!(read(&Shape { style, look: "<a:noFill/><a:ln w=\"25400\"/>", ..SHAPE }), "lines=2pt,#2f528f");
    assert_eq!(read(&Shape { style: &style.replace("idx=\"2\"", "idx=\"0\"").replace("idx=\"1\"", "idx=\"0\""), ..SHAPE }), "lines=none");
    // A quarter as dark, and four fifths of the way to white.
    let light = |change: &str| read(&Shape { look: &format!("<a:solidFill><a:schemeClr val=\"accent1\">{change}</a:schemeClr></a:solidFill>"), ..SHAPE });
    assert_eq!([light("<a:lumMod val=\"75000\"/>"), light("<a:lumMod val=\"20000\"/><a:lumOff val=\"80000\"/>")], ["lines=none background=#2f5597", "lines=none background=#dae3f3"]);
    assert_eq!(read(&Shape { look: "<a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill><a:ln><a:solidFill><a:schemeClr val=\"tx2\"/></a:solidFill></a:ln>", ..SHAPE }), "lines=0.75pt,#44546a background=#ffffff");
}

#[test]
fn a_box_of_the_older_way_is_read() {
    let place = "from-left=10mm lower=-1mm";
    let square = "<w10:wrap type=\"square\"/>";
    for (drawn, stands) in [
        // Of what nothing is said is a thin black line on white.
        (older("", "", "", ""), "wrap=over width=50mm lines=0.75pt,#000000 background=#ffffff height=exactly-20mm room=1.3,2.5,1.3,2.5mm"),
        (older("", " filled=\"f\" stroked=\"f\"", square, " inset=\"0,1mm,,3mm\""), "width=50mm lines=none height=exactly-20mm room=1,2.5,3,0mm"),
        (older("v-text-anchor:middle", " fillcolor=\"#fc0 [3207]\" strokecolor=\"red\" strokeweight=\"1.5pt\"", &format!("<v:stroke dashstyle=\"dash\"/>{square}"), " style=\"mso-fit-shape-to-text:t\""), "width=50mm lines=1.5pt,dashed,#ff0000 background=#ffcc00 stands=middle room=1.3,2.5,1.3,2.5mm"),
        (older("", " strokeweight=\"3pt\"", "<v:stroke linestyle=\"thinThin\"/><v:fill opacity=\"0\"/>", " style=\"mso-next-textbox:#Box\""), "wrap=over width=50mm lines=1pt,double,#000000 height=exactly-20mm room=1.3,2.5,1.3,2.5mm"),
    ] { assert_eq!(says(&drawn), format!("{place} {stands}"), "{drawn}"); }
}

/// What is no upright box with straight sides at a place of its own stays something the file has.
#[test]
fn other_shapes_stay_as_they_are() {
    let drawn = SHAPE.drawn();
    let inline = { let at = drawn.find("<wp:anchor").unwrap(); let from = drawn.find("<wp:extent").unwrap(); [&drawn[..at], "<wp:inline>", &drawn[from..]].concat().replace("</wp:anchor>", "</wp:inline>").replace(SHAPE.wrap, "") };
    let others = [
        drawn.replace("prst=\"rect\"", "prst=\"ellipse\""), drawn.replace("<a:xfrm>", "<a:xfrm rot=\"5400000\">"), drawn.replace("vert=\"horz\"", "vert=\"vert270\""), inline,
        drawn.replace("<wps:wsp>", "<wpg:wgp><wps:wsp>").replace("</wps:wsp>", "</wps:wsp></wpg:wgp>"), drawn.replace("<wps:txbx>", "<wps:txbx id=\"3\">"),
        older("rotation:90", "", "", ""), older("", "", "", " style=\"layout-flow:vertical\""), older("", "", "", " style=\"mso-next-textbox:#Other\""), older("", "", "", "").replace("position:absolute", "position:relative"),
    ];
    for drawn in others {
        let document = read(&drawn);
        assert_eq!((boxes(&document).len(), words(&document)), (0, vec!["one\u{FFFC} two", "three"]), "{drawn}");
        assert!(document.things.iter().any(|thing| matches!(thing, Thing::Kept(kept) if matches!(kept.what.as_str(), "frame" | "shapes"))), "{drawn}");
    }
    // One with rounded corners is read, and keeps them.
    assert_eq!(boxes(&read(&drawn.replace("prst=\"rect\"", "prst=\"roundRect\""))).len(), 1);
}

#[test]
fn a_box_is_left_as_it_is_and_changed() {
    let look = "<a:solidFill><a:srgbClr val=\"FFF2CC\"/></a:solidFill><a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"C00000\"/></a:solidFill><a:miter lim=\"8\"/></a:ln><a:effectLst><a:glow rad=\"1\"/></a:effectLst>";
    let drawn = Shape { form: &SHAPE.form.replace("rect", "roundRect"), look, body: " upright=\"1\"><a:noAutofit/>", words: "<w:p><w:r><w:t>aside</w:t></w:r></w:p><w:p><w:r><w:t>and more</w:t></w:r></w:p>", ..SHAPE }.drawn();
    let file = holding(&body(&drawn));
    let document = opened(&file).unwrap();
    assert_eq!(words(&document), ["one\u{FFFC} two", "three", "aside", "and more"]);
    assert_eq!(content(&document), (part(&file, "word/document.xml"), Left::new()));
    // The text around another paragraph that was changed is the file's own.
    let mut other = document.clone();
    other.paragraphs[1].rich.push("!", Look::default());
    other.paragraphs[1].origin = None;
    assert!(content(&other).0.contains(&drawn));
    // Another word in it, or beside it: all that is said of the shape stays, but for how older programs are to draw it.
    for (at, words) in [(2, "aside!"), (0, "one\u{FFFC} two!")] {
        let mut other = document.clone();
        other.paragraphs[at].rich.push("!", Look::default());
        other.paragraphs[at].origin = None;
        let (text, left) = content(&other);
        let stays = [&drawn[drawn.find("<mc:AlternateContent").unwrap()..drawn.find("<w:txbxContent>").unwrap()], &drawn[drawn.find("</w:txbxContent>").unwrap()..drawn.find(FALLBACK).unwrap()]];
        assert!(stays.iter().all(|part| text.contains(part)) && !text.contains("mc:Fallback") && left.is_empty(), "{left:?} {text}");
        assert!(opened(&made(&other).bytes).unwrap().paragraphs[at].text() == words);
    }
    // It looks otherwise: what is said of its corners and its glow stays.
    let mut other = document.clone();
    let id = 1 + other.things.iter().position(|thing| matches!(thing, Thing::Box(_))).unwrap();
    let Some(Thing::Box(one)) = other.things.get_mut(id - 1) else { unreachable!() };
    *one = attributes::boxed("{align=right from-top=60mm wrap=left width=40mm lines=2pt,dashed,#0000ff background=none stands=bottom room=1,2,3,4mm}", "box-1").unwrap().0;
    for paragraph in &mut other.paragraphs { paragraph.origin = None; }
    let (text, left) = content(&other);
    let whole = ["prst=\"roundRect\"", "<a:glow rad=\"1\"/>", "descr=\"why\"", "upright=\"1\"", "<a:noFill/><a:ln w=\"25400\"><a:solidFill><a:srgbClr val=\"0000FF\"/></a:solidFill><a:prstDash val=\"dash\"/></a:ln>", "<wp:align>right</wp:align>", "relativeFrom=\"page\"><wp:posOffset>2160000<", "wrapText=\"left\"", "lIns=\"144000\" tIns=\"36000\" rIns=\"72000\" bIns=\"108000\" anchor=\"b\"><a:spAutoFit/></wps:bodyPr>"];
    for says in whole { assert!(text.contains(says), "{says}: {text}"); }
    assert!(left.is_empty() && !text.contains("C00000") && text.matches("cx=\"1440000\"").count() == 2, "{text}");
    assert_eq!(boxes(&opened(&made(&other).bytes).unwrap()), ["align=right from-top=60mm wrap=left width=40mm lines=2pt,dashed,#0000ff stands=bottom room=1,2,3,4mm"]);
}

/// Words that say no colour have that of their shape, if it has one for them; written again they do not say it.
#[test]
fn words_take_the_colour_of_their_shape() {
    let style = |ink: &str| format!("<wps:style><a:lnRef idx=\"0\"/><a:fillRef idx=\"0\"/><a:effectRef idx=\"0\"/><a:fontRef idx=\"minor\">{ink}</a:fontRef></wps:style>");
    let run = |says: &str, text: &str| format!("<w:r>{}<w:t>{text}</w:t></w:r>", if says.is_empty() { String::new() } else { format!("<w:rPr>{says}</w:rPr>") });
    let said = format!("<w:p>{}{}{}</w:p><w:p>{}</w:p>", run("", "plain"), run("<w:color w:val=\"FF0000\"/>", "red"), run("<w:color w:val=\"auto\"/>", "black"), run("<w:b/>", "bold"));
    let inks = |document: &Document| -> Vec<String> { document.paragraphs[2..].iter().flat_map(|p| p.rich.spans().map(|(range, look)| format!("{}{}", &p.text()[range], look.colour.map_or(String::new(), |[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}")))).collect::<Vec<_>>()).collect() };
    let white = style("<a:schemeClr val=\"lt1\"/>");
    let drawn = Shape { style: &white, words: &said, ..SHAPE }.drawn();
    let file = holding(&body(&drawn));
    let document = opened(&file).unwrap();
    assert_eq!(inks(&document), ["plain#ffffff", "red#ff0000", "black", "bold#ffffff"]);
    // The words around it are as they were; black, which is what words are anyway, and no colour are none.
    assert!(document.paragraphs[..2].iter().all(|p| p.rich.runs.iter().all(|run| run.look.colour.is_none())));
    for none in ["<a:schemeClr val=\"dk1\"/>", ""] { assert_eq!(inks(&read(&Shape { style: &style(none), words: &said, ..SHAPE }.drawn())), ["plain", "red#ff0000", "black", "bold"]); }
    assert_eq!(content(&document), (part(&file, "word/document.xml"), Left::new()));
    // Another word of that colour says none, one that has none is said to be black, and all is there again.
    let mut other = document.clone();
    let white = Look { colour: Some([0xFF; 3]), ..Look::default() };
    for (text, look) in [(" more", white), (" dark", Look::default()), (" blue", Look { colour: Some([0, 0, 0xFF]), ..Look::default() })] { other.paragraphs[2].rich.push(text, look); }
    other.paragraphs[2].origin = None;
    let (text, left) = content(&other);
    let inner = &text[text.find("<w:txbxContent>").unwrap()..text.find("</w:txbxContent>").unwrap()];
    let colours: Vec<&str> = inner.split("<w:color w:val=\"").skip(1).map(|rest| rest.split('"').next().unwrap()).collect();
    assert_eq!((colours, left), (vec!["FF0000", "auto", "auto", "0000FF"], Left::new()), "{inner}");
    assert_eq!(inks(&opened(&made(&other).bytes).unwrap()), ["plain#ffffff", "red#ff0000", "black", " more#ffffff", " dark", " blue#0000ff", "bold#ffffff"]);
    // So it is when the shape is another one, and in a new box, whose shape has no colour for them, they say it.
    let id = 1 + other.things.iter().position(|thing| matches!(thing, Thing::Box(_))).unwrap();
    if let Some(Thing::Box(one)) = other.things.get_mut(id - 1) { one.walls.room = [40; 4]; }
    let again = opened(&made(&other).bytes).unwrap();
    assert_eq!(inks(&again), inks(&other));
    other.originals.remove(&(id as Id));
    let (text, _) = content(&other);
    assert!(text.contains("<w:color w:val=\"FFFFFF\"/>") && !text.contains("a:fontRef"), "{text}");
    assert_eq!(inks(&opened(&made(&other).bytes).unwrap()), inks(&other));
}

/// So has a number of the page that stands in it, and letters filled with several colours have none of it; words given another colour are
/// not filled any more.
#[test]
fn numbers_and_filled_letters_in_a_shape() {
    let style = "<wps:style><a:lnRef idx=\"0\"/><a:fillRef idx=\"0\"/><a:effectRef idx=\"0\"/><a:fontRef idx=\"minor\"><a:schemeClr val=\"lt1\"/></a:fontRef></wps:style>";
    let fill = "<w14:textFill xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><w14:gradFill><w14:gsLst><w14:gs w14:pos=\"0\"><w14:srgbClr w14:val=\"0000FF\"/></w14:gs></w14:gsLst></w14:gradFill></w14:textFill>";
    let said = format!("<w:p><w:r><w:t xml:space=\"preserve\">page </w:t></w:r><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p><w:p><w:r><w:rPr>{fill}</w:rPr><w:t>filled</w:t></w:r></w:p>");
    let file = holding(&body(&Shape { style, words: &said, ..SHAPE }.drawn()));
    let document = opened(&file).unwrap();
    let inks = |document: &Document, nth: usize| -> Vec<Option<[u8; 3]>> { document.paragraphs[nth].rich.runs.iter().map(|run| run.look.colour).collect() };
    let white = Some([0xFF; 3]);
    assert_eq!((inks(&document, 2), inks(&document, 3)), (vec![white; 2], vec![None]));
    assert!(matches!(document.get(document.paragraphs[2].rich.runs[1].look.object), Some(Thing::Count(Count::Page))));
    let mut other = document.clone();
    for nth in [2, 3] { other.paragraphs[nth].rich.push("!", Look::default()); other.paragraphs[nth].origin = None; }
    let (text, _) = content(&other);
    // Only the new word says that it is black: the others are as they were.
    assert_eq!((text.matches("<w:color ").count(), text.matches("<w:color w:val=\"auto\"/>").count(), text.matches("<w14:textFill").count()), (2, 2, 1), "{text}");
    let again = opened(&made(&other).bytes).unwrap();
    assert_eq!((inks(&again, 2), inks(&again, 3)), (vec![white, white, None], vec![None; 2]));
    let red = Some([0xFF, 0, 0]);
    for (nth, run) in [(2, 1), (3, 0)] { other.paragraphs[nth].rich.runs[run].look.colour = red; }
    let (text, _) = content(&other);
    assert!(text.matches("<w:color w:val=\"FF0000\"/>").count() >= 2 && !text.contains("textFill"), "{text}");
    let again = opened(&made(&other).bytes).unwrap();
    assert_eq!((inks(&again, 2), inks(&again, 3)), (vec![white, red, None], vec![red, None]));
}

/// A box of the older way keeps its shape while only its words change; one that looks otherwise is drawn in the newer way.
#[test]
fn a_box_of_the_older_way_is_changed() {
    let drawn = older("", "", "<w10:wrap type=\"square\"/>", "");
    let mut document = read(&drawn);
    document.paragraphs[2].rich.push("!", Look::default());
    document.paragraphs[2].origin = None;
    let text = content(&document).0;
    assert!(text.contains(&drawn[drawn.find("<w:pict").unwrap()..drawn.find("<w:p>").unwrap()]) && text.contains("aside") && !text.contains("wps:"), "{text}");
    let Some(Thing::Box(one)) = document.things.iter_mut().find(|thing| matches!(thing, Thing::Box(_))) else { unreachable!() };
    one.wide = 400;
    for paragraph in &mut document.paragraphs { paragraph.origin = None; }
    let text = content(&document).0;
    assert!(text.contains("Requires=\"wps\"") && !text.contains("w:pict"), "{text}");
    assert_eq!(boxes(&opened(&made(&document).bytes).unwrap()), ["from-left=10mm lower=-1mm width=40mm lines=0.75pt,#000000 background=#ffffff height=exactly-20mm room=1.3,2.5,1.3,2.5mm"]);
}

/// One made here, with a list and a table in it; what such a file cannot have is told.
#[test]
fn a_new_box_is_written() {
    let text = "one[^box-1]{align=right lower=5mm width=60mm line-above=1pt,#000000 line-below=2pt,#c00000 height=10mm} and[^b]{align=left width=30mm} so[^box-1]\n\n[^box-1]: a[^n]\n\n    - b\n\n    ::: table\n    ::: row head\n    ::: cell\n    c\n    :::\n\n[^b]: d\n\n[^n]: note\n";
    let document = blocks::read(&format!("---\nwrite: 2\n---\n\n{text}")).unwrap();
    let written = made(&document);
    assert_eq!((written.lost, written.left.iter().map(|(what, _)| what.as_str()).collect::<Vec<_>>()), (None, vec!["notes in boxes, whose signs now stand beside the boxes", "second signs of one box", "lines of boxes that are not alike at all sides"]));
    let again = opened(&written.bytes).unwrap();
    assert_eq!(words(&again), ["one\u{FFFC}\u{FFFC} and\u{FFFC} so", "a", "b", "c", "", "d", "note"]);
    assert_eq!(boxes(&again), ["align=right lower=5mm width=60mm lines=2pt,#c00000", "align=left width=30mm"]);
    assert!(matches!(again.paragraphs[3].within[..], [Frame::Box(_), Frame::Cell(_)]) && matches!(again.paragraphs[2].within[..], [Frame::Box(_), Frame::Item(_)]));
    assert_eq!(content(&again).0, part(&written.bytes, "word/document.xml"));
    // Named again and written anew it is the same.
    let mut anew = again.clone();
    for paragraph in &mut anew.paragraphs { paragraph.origin = None; }
    assert_eq!(boxes(&opened(&made(&anew).bytes).unwrap()), boxes(&again));
}

/// A box is as high there as its words or exactly so high, and has no comments; those of its words stand at its sign.
#[test]
fn what_boxes_cannot_have_there_is_told() {
    let document = blocks::read("---\nwrite: 2\n---\n\none[^box-1]{align=right width=60mm height=40mm} two\n\n[^box-1]: a[note]{.comment-start id=\"1\" author=\"Ann\" date=\"2026-12-31T10:00:00\"} b[]{.comment-end id=\"1\"}\n").unwrap();
    assert_eq!(document.comments.len(), 1);
    let written = made(&document);
    assert_eq!((written.lost, written.left.iter().map(|(what, _)| what.as_str()).collect::<Vec<_>>()), (None, vec!["places of comments in notes and boxes: they stand at the signs of these", "least heights of boxes, which grow and shrink with their words there"]));
    let again = opened(&written.bytes).unwrap();
    assert_eq!(boxes(&again), ["align=right width=60mm"]);
    // Until somebody changes its words there it is as high as here.
    assert!(part(&written.bytes, "word/document.xml").contains("cx=\"2160000\" cy=\"1440000\""));
    let said: Vec<&str> = again.paragraphs.iter().flat_map(|p| p.rich.spans().filter(|(_, look)| look.said != 0).map(|(range, _)| &p.text()[range])).collect();
    assert_eq!((again.comments.len(), said), (1, vec!["\u{FFFC}"]));
}

/// Numbers of captions in boxes are counted where these stand; what older programs are to show says them again and does not count.
#[test]
fn captions_in_boxes_are_counted() {
    let number = |is: &str| format!("<w:r><w:t xml:space=\"preserve\">Figure </w:t></w:r><w:fldSimple w:instr=\" SEQ Figure \\* ARABIC \"><w:r><w:t>{is}</w:t></w:r></w:fldSimple>");
    let words = format!("<w:p>{}</w:p>", number("2"));
    let drawn = Shape { words: &words, ..SHAPE }.drawn().replace("<w:r><w:t>aside, as it was</w:t></w:r>", &number("2"));
    let file = holding(&format!("<w:p>{}</w:p><w:p><w:r><w:t>x</w:t></w:r>{drawn}{}</w:p><w:p>{}</w:p>", number("1"), number("3"), number("4")));
    let mut document = opened(&file).unwrap();
    let numbers = |document: &Document| document.paragraphs.iter().flat_map(|p| p.rich.spans().filter_map(|(_, look)| match document.get(look.object) { Some(Thing::Nth { is, .. }) => Some(*is), _ => None })).collect::<Vec<_>>();
    // In the order of the paragraphs: those of the box stand behind the text.
    assert_eq!(numbers(&document), [1, 3, 4, 2]);
    assert_eq!(content(&document), (part(&file, "word/document.xml"), Left::new()));
    document.paragraphs.remove(0);
    refers::followed(&mut document);
    assert_eq!(numbers(&document), [2, 3, 1]);
    let (text, left) = content(&document);
    let shows: Vec<&str> = text.split("SEQ Figure").skip(1).map(|rest| rest.split_once("<w:t>").unwrap().1.split('<').next().unwrap()).collect();
    assert!(left.is_empty() && shows == ["1", "2", "3"], "{left:?} {shows:?} {text}");
}
