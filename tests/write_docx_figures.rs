//! What `.docx` files have drawn (000-APP-0406), for tests/write_docx_host.rs: shapes, groups and lines of both ways of drawing, what is
//! told of what is not drawn, and the file left as it was.
use super::*;
use crate::figure::{Figure, Head, Inside, Step, DASHES, FAR, POINT};
use crate::site::{Across, Down, Site, Wrap};
use std::rc::Rc;

const NAMES: &str = "xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" xmlns:wpg=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\" xmlns:wpc=\"http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas\" xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\"";
/// A drawing of 100 by 50 points in the line of words, or so large.
fn newer(inner: &str) -> String { sized(inner, 1_270_000, 635_000) }
pub fn sized(inner: &str, wide: i64, high: i64) -> String {
    let kind = inner[1..].split([' ', '>']).next().unwrap();
    format!("<w:r><w:drawing {NAMES}><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"><wp:extent cx=\"{wide}\" cy=\"{high}\"/><wp:docPr id=\"1\" name=\"one\"/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"{kind}\">{inner}</a:graphicData></a:graphic></wp:inline></w:drawing></w:r>")
}
pub fn placed(x: i64, y: i64, wide: i64, high: i64, more: &str) -> String { format!("<a:xfrm{more}><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{wide}\" cy=\"{high}\"/></a:xfrm>") }
/// A shape: where it is, its form and what is said of its looks.
pub fn shape(place: &str, form: &str, look: &str) -> String { format!("<wps:wsp><wps:cNvSpPr/><wps:spPr>{place}{form}{look}</wps:spPr><wps:bodyPr/></wps:wsp>") }
pub fn form(name: &str) -> String { format!("<a:prstGeom prst=\"{name}\"><a:avLst/></a:prstGeom>") }
fn whole() -> String { placed(0, 0, 1_270_000, 635_000, "") }
pub fn solid(ink: &str) -> String { format!("<a:solidFill><a:srgbClr val=\"{ink}\"/></a:solidFill>") }
fn lined(inner: &str) -> String { format!("<a:noFill/><a:ln w=\"12700\">{}{inner}</a:ln>", solid("000000")) }
fn older(inner: &str) -> String { format!("<w:r><w:pict {NAMES}>{inner}</w:pict></w:r>") }

pub fn body(drawn: &str) -> String { format!("<w:p><w:r><w:t>one</w:t></w:r>{drawn}<w:r><w:t xml:space=\"preserve\"> two</w:t></w:r></w:p>") }
pub fn figures(document: &Document) -> Vec<Rc<Figure>> { document.things.iter().filter_map(|thing| match thing { Thing::Kept(kept) => kept.drawn.clone(), _ => None }).collect() }
fn figure(drawn: &str) -> Option<Rc<Figure>> { let mut all = figures(&opened(&holding(&body(drawn))).unwrap()); assert!(all.len() < 2, "{drawn}"); all.pop() }
/// Points with one figure behind the point, none for a 0.
pub fn point(n: i32) -> String { let n = (f64::from(n) / f64::from(POINT) * 10.0).round() / 10.0; format!("{}", if n == 0.0 { 0.0 } else { n }) }
/// All that is drawn, in words.
pub fn said(figure: &Figure) -> String {
    let mut out = format!("{}x{}", point(figure.wide), point(figure.high));
    for part in &figure.parts {
        out.push_str(" |");
        for step in &part.steps {
            let (sign, all): (&str, &[i32]) = match step { Step::Move(p) => (" M", p), Step::Line(p) => (" L", p), Step::Curve(p) => (" C", p), Step::Close => (" Z", &[]) };
            out.push_str(sign);
            out.push_str(&all.iter().map(|n| point(*n)).collect::<Vec<_>>().join(","));
        }
        let ink = |tint: &crate::figure::Tint| { let [r, g, b] = tint.ink; format!("#{r:02x}{g:02x}{b:02x}{}", if tint.there < 255 { format!("/{}", tint.there) } else { String::new() }) };
        if let Some(ground) = &part.ground { out.push_str(&format!(" {}", ink(ground))); }
        if let Some(line) = &part.line { out.push_str(&format!(" line={}{}{}{},{}", point(line.thick), if line.dash > 0 { format!(",{}", DASHES[usize::from(line.dash)].0) } else { String::new() }, if line.round { ",round" } else { "" }, if line.sharp { ",sharp" } else { "" }, ink(&line.tint))); }
    }
    if !figure.whole { out.push_str(" ..."); }
    out
}
/// The words and the pictures in what is drawn: behind which part, where, and how they are; `^`: words as long as they are.
pub fn holds(figure: &Figure) -> Vec<String> {
    let at = |place: &[i32; 4]| place.map(point).join(",");
    figure.inner.iter().map(|one| match &one.what {
        Inside::Words(words) => {
            let own = words.of.paragraphs.iter().filter(|paragraph| paragraph.within.contains(&Frame::Box(words.id)) && paragraph.kind != Kind::Kept).map(|paragraph| format!("{}{}", paragraph.rich.text, paragraph.rich.runs.first().and_then(|run| run.look.colour).map_or(String::new(), |[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}")))).collect::<Vec<_>>().join("/");
            let Some(Thing::Box(one_of)) = words.of.get(words.id) else { panic!("no box {}", words.id) };
            format!("{} {}{} {own} {:?} {:?}{}", one.after, at(&words.place), if words.turn > 0 { format!("@{}", words.turn) } else { String::new() }, one_of.walls.room, one_of.walls.stand, if words.long { " ^" } else { "" }) + &words.ground.map_or(String::new(), |[r, g, b]| format!(" on #{r:02x}{g:02x}{b:02x}"))
        }
        Inside::Picture { from, place, pose } => format!("{} {} {from} {:?}", one.after, at(place), (pose.cut, pose.mirrored, pose.turn)),
    }).collect()
}
fn says(drawn: &str) -> String { figure(drawn).map_or("nothing".into(), |figure| said(&figure)) }
const RECT: &str = "100x50 | M0,0 L100,0 L100,50 L0,50 Z";

#[test]
fn shapes_of_both_ways_are_read() {
    let old = "style=\"width:100pt;height:50pt\"";
    let line = |inner: &str| format!("<a:ln w=\"25400\"{inner}</a:ln>");
    for (new, was, stands) in [
        (format!("{}{}", solid("FF0000"), line(&format!(">{}", solid("0000FF")))), format!("<v:rect {old} fillcolor=\"red\" strokecolor=\"blue\" strokeweight=\"2pt\"/>"), "#ff0000 line=2,#0000ff"),
        (format!("<a:noFill/>{}", line(&format!(" cap=\"rnd\">{}<a:prstDash val=\"sysDot\"/><a:miter/>", solid("102030")))), format!("<v:rect {old} filled=\"f\" strokecolor=\"#102030\" strokeweight=\"2pt\"><v:stroke dashstyle=\"1 1\" endcap=\"round\" joinstyle=\"miter\"/></v:rect>"), "line=2,sysDot,round,sharp,#102030"),
        (format!("{}<a:ln><a:noFill/></a:ln>", solid("00FF00")), format!("<v:rect {old} fillcolor=\"lime [3204]\" stroked=\"f\"/>"), "#00ff00"),
        // Half of what is behind it is seen; an own ground out of two is their mean.
        ("<a:solidFill><a:srgbClr val=\"FF0000\"><a:alpha val=\"50000\"/></a:srgbClr></a:solidFill><a:ln><a:noFill/></a:ln>".into(), format!("<v:rect {old} fillcolor=\"red\" stroked=\"f\"><v:fill opacity=\".5\"/></v:rect>"), "#ff0000/128"),
        ("<a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"000000\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"FF8040\"/></a:gs></a:gsLst></a:gradFill><a:ln><a:noFill/></a:ln>".into(), format!("<v:rect {old} fillcolor=\"black\" stroked=\"f\"><v:fill color2=\"#ff8040\" type=\"gradient\"/></v:rect>"), "#7f4020"),
        ("<a:pattFill prst=\"pct50\"><a:fgClr><a:srgbClr val=\"000000\"/></a:fgClr><a:bgClr><a:srgbClr val=\"FFFFFF\"/></a:bgClr></a:pattFill><a:ln><a:noFill/></a:ln>".into(), format!("<v:rect {old} fillcolor=\"black\" stroked=\"f\"><v:fill color2=\"white\" type=\"pattern\"/></v:rect>"), "#7f7f7f"),
        // A line of no thickness is as thin as can be seen.
        (format!("<a:noFill/><a:ln w=\"0\">{}</a:ln>", solid("000000")), format!("<v:rect {old} filled=\"f\" strokeweight=\"0\"/>"), "line=0.3,#000000"),
    ] {
        assert_eq!(says(&newer(&shape(&whole(), &form("rect"), &new))), format!("{RECT} {stands}"), "{new}");
        assert_eq!(says(&older(&was)), format!("{RECT} {stands}"), "{was}");
    }
    // Nothing said: the newer way has neither a ground nor a line, the older one a white and a black one.
    assert_eq!(says(&newer(&shape(&whole(), &form("rect"), ""))), "100x50");
    assert_eq!(says(&older(&format!("<v:rect {old}/>"))), format!("{RECT} #ffffff line=0.8,#000000"));
    // The same form by its name, by its number and by its outline.
    let ink = format!("{}<a:ln><a:noFill/></a:ln>", solid("FF0000"));
    let triangle = "100x50 | M0,50 L50,0 L100,50 Z #ff0000";
    assert_eq!(says(&newer(&shape(&whole(), &form("triangle"), &ink))), triangle);
    assert_eq!(says(&older(&format!("<v:shape type=\"#_x0000_t5\" {old} fillcolor=\"red\" stroked=\"f\"/>"))), triangle);
    let kind = "<v:shapetype id=\"_x0000_t5\" coordsize=\"21600,21600\" o:spt=\"5\" adj=\"10800\" path=\"m@0,l,21600r21600,xe\"><v:formulas><v:f eqn=\"val #0\"/></v:formulas></v:shapetype>";
    let outlined = |adj: &str| says(&older(&format!("{kind}<v:shape type=\"#_x0000_t5\" {old}{adj} fillcolor=\"red\" stroked=\"f\"/>")));
    assert_eq!(outlined(""), "100x50 | M50,0 L0,50 L100,50 Z #ff0000");
    assert_eq!(outlined(" adj=\"5400\""), "100x50 | M25,0 L0,50 L100,50 Z #ff0000");
    assert_eq!(says(&newer(&shape(&whole(), "<a:prstGeom prst=\"triangle\"><a:avLst><a:gd name=\"adj\" fmla=\"val 25000\"/></a:avLst></a:prstGeom>", &ink))), "100x50 | M0,50 L25,0 L100,50 Z #ff0000");
    // Lines, which are told by their points in the older way.
    let line = "100x50 | M0,0 L100,50 line=1,#000000";
    assert_eq!(says(&newer(&shape(&whole(), &form("line"), &lined("")))), line);
    assert_eq!(says(&older("<v:line from=\"30pt,20pt\" to=\"130pt,70pt\" strokeweight=\"1pt\"/>")), line);
    assert_eq!(says(&older("<v:polyline points=\"0,0 40pt,0,40pt,30pt\" filled=\"f\" strokeweight=\"1pt\"/>")), "40x30 | M0,0 L40,0 L40,30 line=1,#000000");
}

/// What stands beside the words says where.
#[test]
fn shapes_stand_where_the_file_has_them() {
    let of = |drawn: &str| figure(drawn).unwrap().site;
    assert_eq!(of(&newer(&shape(&whole(), &form("rect"), &lined("")))), None);
    let anchored = newer(&shape(&whole(), &form("rect"), &lined(""))).replace("wp:inline", "wp:anchor").replace("<wp:extent", "<wp:positionH relativeFrom=\"column\"><wp:posOffset>360000</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>720000</wp:posOffset></wp:positionV><wp:wrapNone/><wp:extent");
    let stands = Some(Site { across: Across::At(100), down: Down::Lower(200), wrap: Wrap::Over });
    assert_eq!(of(&anchored), stands);
    assert_eq!(of(&older("<v:rect style=\"position:absolute;margin-left:10mm;margin-top:20mm;width:100pt;height:50pt;z-index:3\"/>")), stands);
    // A line stands where its points are.
    assert_eq!(of(&older("<v:line style=\"position:absolute;z-index:3\" from=\"10mm,20mm\" to=\"30mm,40mm\"/>")), stands);
}

/// The dots that a point of a shape is at, in a figure that is mirrored first and then turned.
#[test]
fn shapes_are_mirrored_and_turned() {
    // Its corners: the one between the two short sides is at the lower left.
    let new = |more: &str| says(&newer(&shape(&placed(0, 0, 1_270_000, 635_000, more), &form("rtTriangle"), &lined(""))));
    let old = |more: &str| says(&older(&format!("<v:shape type=\"#_x0000_t6\" style=\"width:100pt;height:50pt{more}\" filled=\"f\" strokeweight=\"1pt\"/>")));
    for (dml, vml, stands) in [
        ("", "", "100x50 | M0,50 L0,0 L100,50 Z"),
        (" flipH=\"1\"", ";flip:x", "100x50 | M100,50 L100,0 L0,50 Z"),
        (" flipV=\"1\"", ";flip:y", "100x50 | M0,0 L0,50 L100,0 Z"),
        (" rot=\"5400000\"", ";rotation:90", "50x100 | M0,0 L50,0 L0,100 Z"),
        (" rot=\"10800000\" flipH=\"1\"", ";rotation:180;flip:x", "100x50 | M0,0 L0,50 L100,0 Z"),
        // One that is mirrored once has its turn told the other way round in the older way.
        (" rot=\"5400000\" flipH=\"1\"", ";rotation:-90;flip:x", "50x100 | M0,100 L50,100 L0,0 Z"),
        (" rot=\"16200000\" flipV=\"1\"", ";rotation:90;flip:y", "50x100 | M0,100 L50,100 L0,0 Z"),
        (" rot=\"5400000\" flipH=\"1\" flipV=\"1\"", ";rotation:90;flip:x y", "50x100 | M50,100 L0,100 L50,0 Z"),
        (" rot=\"5400000\"", ";rotation:5898240fd", "50x100 | M0,0 L50,0 L0,100 Z"),
    ] {
        assert_eq!(new(dml), format!("{stands} line=1,#000000"), "{dml}");
        assert_eq!(old(vml), format!("{stands} line=1,#000000"), "{vml}");
    }
}

#[test]
fn groups_hold_shapes_in_lengths_of_their_own() {
    // A group of 200 by 100 points, which are 2000 by 1000 of its own from 100, 50 on; one more of them in it.
    let group = |place: &str, inner: &str| format!("<wpg:grpSpPr>{}</wpg:grpSpPr>{inner}", place.replace("</a:xfrm>", "<a:chOff x=\"100\" y=\"50\"/><a:chExt cx=\"2000\" cy=\"1000\"/></a:xfrm>"));
    let one = |x, y, wide, high, more: &str| shape(&placed(x, y, wide, high, more), &form("rect"), "<a:grpFill/><a:ln><a:noFill/></a:ln>");
    let place = |more: &str| placed(0, 0, 2_540_000, 1_270_000, more);
    let new = |more: &str| says(&sized(&format!("<wpg:wgp><wpg:cNvGrpSpPr/>{}</wpg:wgp>", group(&place(more).replace("</a:xfrm>", &format!("</a:xfrm>{}", solid("FF0000"))), &format!("{}<wpg:grpSp><wpg:cNvPr id=\"7\" name=\"\"/>{}</wpg:grpSp>", one(100, 50, 500, 200, ""), group(&placed(1100, 550, 1000, 500, ""), &one(1100, 50, 1000, 500, " rot=\"10800000\""))))), 2_540_000, 1_270_000));
    let rect = |x: i32, y: i32, wide: i32, high: i32| format!("<v:rect style=\"position:absolute;left:{x};top:{y};width:{wide};height:{high}\" fillcolor=\"red\" stroked=\"f\"/>");
    let old = |more: &str| says(&older(&format!("<v:group style=\"width:200pt;height:100pt{more}\" coordorigin=\"100,50\" coordsize=\"2000,1000\">{}<v:group style=\"position:absolute;left:1100;top:550;width:1000;height:500\" coordorigin=\"100,50\" coordsize=\"2000,1000\">{}</v:group></v:group>", rect(100, 50, 500, 200), rect(1100, 50, 1000, 500).replace("height:500", "height:500;rotation:180"))));
    let stands = "200x100 | M0,0 L50,0 L50,20 L0,20 Z #ff0000 | M200,75 L150,75 L150,50 L200,50 Z #ff0000";
    assert_eq!((new(""), old("")), (stands.into(), stands.into()));
    let turned = "100x200 | M100,0 L100,50 L80,50 L80,0 Z #ff0000 | M25,200 L25,150 L50,150 L50,200 Z #ff0000";
    assert_eq!((new(" rot=\"5400000\""), old(";rotation:90")), (turned.into(), turned.into()));
    let mirrored = "200x100 | M200,0 L150,0 L150,20 L200,20 Z #ff0000 | M0,75 L50,75 L50,50 L0,50 Z #ff0000";
    assert_eq!((new(" flipH=\"1\""), old(";flip:x")), (mirrored.into(), mirrored.into()));
    // A canvas has a ground and a line of its own under what it has.
    let canvas = format!("<wpc:wpc><wpc:bg>{}</wpc:bg><wpc:whole><a:ln w=\"12700\">{}</a:ln></wpc:whole>{}</wpc:wpc>", solid("FFFF00"), solid("0000FF"), shape(&placed(127_000, 127_000, 254_000, 254_000, ""), &form("rect"), &format!("{}<a:ln><a:noFill/></a:ln>", solid("FF0000"))));
    assert_eq!(says(&newer(&canvas)), format!("{RECT} #ffff00 | M0,0 L100,0 L100,50 L0,50 Z line=1,#0000ff | M10,10 L30,10 L30,30 L10,30 Z #ff0000"));
    // What another program drew has the drawing language's own names, and is made as large as the page has it.
    let other = shape(&placed(1_270_000, 635_000, 1_270_000, 635_000, ""), &form("rect"), &format!("{}<a:ln><a:noFill/></a:ln>", solid("FF0000"))).replace("wps:", "a:");
    let locked = |words: &str| format!("<lc:lockedCanvas xmlns:lc=\"locked\"><a:nvGrpSpPr/><a:grpSpPr><a:xfrm><a:off x=\"9\" y=\"9\"/><a:ext cx=\"2540000\" cy=\"1270000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"2540000\" cy=\"1270000\"/></a:xfrm></a:grpSpPr><a:grpSp><a:grpSpPr/>{}</a:grpSp></lc:lockedCanvas>", other.replace("</a:wsp>", &format!("{words}</a:wsp>")).replace("a:wsp>", "a:sp>"));
    assert_eq!(says(&newer(&locked(""))), "100x50 | M50,25 L100,25 L100,50 L50,50 Z #ff0000");
    let document = opened(&holding(&body(&newer(&locked("<a:txSp><a:txBody><a:p><a:r><a:t>Said in it</a:t></a:r></a:p></a:txBody></a:txSp>"))))).unwrap();
    assert!(document.things.iter().any(|thing| matches!(thing, Thing::Kept(kept) if kept.what == "shapes" && kept.words == "Said in it" && kept.drawn.as_ref().is_some_and(|figure| figure.whole && holds(figure) == ["1 50,25,50,25 Said in it [6, 13, 6, 13] Top on #ff0000"]))), "{:?}", document.things);
}

/// What the theme of the file has for a shape is its look where it says none itself.
#[test]
fn shapes_look_as_the_theme_has_them() {
    let style = |fill: u8, line: u8| format!("<wps:style><a:lnRef idx=\"{line}\"><a:srgbClr val=\"0000FF\"/></a:lnRef><a:fillRef idx=\"{fill}\"><a:srgbClr val=\"FF0000\"/></a:fillRef><a:effectRef idx=\"0\"/><a:fontRef idx=\"minor\"/></wps:style><wps:bodyPr/>");
    let of = |look: &str, fill, line| says(&newer(&shape(&whole(), &form("rect"), look).replace("<wps:bodyPr/>", &style(fill, line))));
    assert_eq!(of("", 0, 0), "100x50");
    assert_eq!(of("", 1, 0), format!("{RECT} #ff0000"));
    assert!(of("", 1, 1).starts_with(&format!("{RECT} #ff0000 line=")) && of("", 1, 1).ends_with(",#0000ff"), "{}", of("", 1, 1));
    assert_eq!(of("<a:noFill/><a:ln w=\"38100\"/>", 1, 1), format!("{RECT} line=3,#0000ff"));
    assert_eq!(of(&format!("{}<a:ln><a:noFill/></a:ln>", solid("00FF00")), 1, 1), format!("{RECT} #00ff00"));
}

/// Outlines by letters and numbers, and those that the file draws itself.
#[test]
fn outlines_are_read() {
    let old = |path: &str| { let all = says(&older(&format!("<v:shape style=\"width:100pt;height:50pt\" coordsize=\"100,50\" filled=\"f\" strokeweight=\"1pt\" path=\"{path}\"/>"))); all.replace(" line=1,#000000", "").strip_prefix("100x50 | ").unwrap_or(&all).to_string() };
    for (path, stands) in [
        // A number that is not said is 0; what is beside is told from where the path is.
        ("m,l100,,,50xe", "M0,0 L100,0 L0,50 Z"), ("m10,20r30,,,10,-30,xe", "M10,20 L40,20 L40,30 L10,30 Z"), ("m10,10t5,5l50,50e", "M15,15 L50,50"),
        ("m,c10,,20,10,20,20v,10,,20,10,30e", "M0,0 C10,0,20,10,20,20 C20,30,20,40,30,50"),
        // Parts after one another.
        ("m,l10,10em20,20l30,30e", "M0,0 L10,10 | M20,20 L30,30"),
        // Quarters: level first, then upright.
        ("m,10qy10,l20,e", "M0,10 C0,4.5,4.5,0,10,0 L20,0"), ("m,10qx10,l20,e", "M0,10 C5.5,10,10,5.5,10,0 L20,0"),
        // Half of a circle against the clock, from the right to the left: over the top.
        ("ar0,0,40,40,40,20,,20e", "M40,20 C40,9,31,0,20,0 C9,0,0,9,0,20"), ("wa0,0,40,40,40,20,,20e", "M40,20 C40,31,31,40,20,40 C9,40,0,31,0,20"),
        // Only the first of several begins anew.
        ("m90,20wr0,0,40,40,40,20,,20,40,0,80,40,40,20,80,20e", "M40,20 C40,31,31,40,20,40 C9,40,0,31,0,20 L40,20 C40,9,49,0,60,0 C71,0,80,9,80,20"),
        ("al50,25,25,25,,-11796480e", "M75,25 C75,38.8,63.8,50,50,50 C36.2,50,25,38.8,25,25"),
    ] { assert_eq!(old(path), stands, "{path}"); }
    // A part has no line and another no ground.
    assert_eq!(says(&older("<v:shape style=\"width:100pt;height:50pt\" coordsize=\"100,50\" fillcolor=\"red\" strokeweight=\"1pt\" path=\"nsm,l10,,,10xem,nfl20,,,20xe\"/>")), "100x50 | M0,0 L10,0 L0,10 Z #ff0000 | M0,0 L20,0 L0,20 Z line=1,#000000");
    let own = |inner: &str| { let all = says(&newer(&shape(&whole(), &format!("<a:custGeom><a:avLst/>{inner}</a:custGeom>"), &lined("")))); all.replace(" line=1,#000000", "").strip_prefix("100x50 | ").unwrap_or(&all).to_string() };
    let to = |sign: &str, points: &[(&str, &str)]| format!("<a:{sign}>{}</a:{sign}>", points.iter().map(|(x, y)| format!("<a:pt x=\"{x}\" y=\"{y}\"/>")).collect::<String>());
    assert_eq!(own(&format!("<a:gdLst><a:gd name=\"half\" fmla=\"*/ w 1 2\"/></a:gdLst><a:pathLst><a:path>{}{}{}<a:close/></a:path></a:pathLst>", to("moveTo", &[("half", "t")]), to("lnTo", &[("r", "b")]), to("cubicBezTo", &[("r", "vc"), ("hc", "vc"), ("l", "b")]))), "M50,0 L100,50 C100,25,50,25,0,50 Z");
    // Numbers of a path are those of its own size.
    assert_eq!(own(&format!("<a:pathLst><a:path w=\"10\" h=\"10\">{}{}</a:path><a:path w=\"20\" h=\"5\">{}{}</a:path></a:pathLst>", to("moveTo", &[("1", "1")]), to("lnTo", &[("9", "10")]), to("moveTo", &[("10", "1")]), to("quadBezTo", &[("20", "1"), ("20", "4")]))), "M10,5 L90,50 | M50,10 C83.3,10,100,20,100,40");
    assert_eq!(own(&format!("<a:pathLst><a:path>{}<a:arcTo wR=\"127000\" hR=\"127000\" stAng=\"10800000\" swAng=\"5400000\"/></a:path></a:pathLst>", to("moveTo", &[("0", "127000")]))), "M0,10 C0,4.5,4.5,0,10,0");
}

/// Each form that has a name is drawn, however large, and stays about where it is to be; those that point at something go farther.
#[test]
fn every_named_form_is_drawn() {
    let names: Vec<&str> = include_str!("../write/src/office/forms.txt").lines().filter_map(|line| line.split('|').next()).flat_map(|names| names.split(' ')).collect();
    assert!(names.len() >= 130 && names.iter().collect::<std::collections::BTreeSet<_>>().len() == names.len(), "{}", names.len());
    for name in names {
        for (wide, high) in [(100.0, 50.0), (50.0, 100.0), (60.0, 60.0), (0.0, 40.0), (40.0, 0.0), (0.0, 0.0), (1e6, 1.0)] {
            let (forms, words) = crate::office::forms::named(name, &[], wide, high).unwrap_or_else(|| panic!("{name}"));
            assert!(!forms.is_empty() && words.iter().all(|side| side.is_finite()), "{name}");
            for form in &forms {
                let points = form.path.lines(0.5).into_iter().flat_map(|line| line.0);
                let [left, top, right, bottom] = points.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |all, (x, y)| [all[0].min(x), all[1].min(y), all[2].max(x), all[3].max(y)]);
                let far = if name.to_lowercase().contains("callout") || wide * high == 0.0 { 1.5 } else if name.starts_with("curvedConnector") || name.starts_with("bentConnector") { 0.01 } else { 0.12 };
                let far = far * wide.max(high) + 0.01;
                assert!(left >= -far && top >= -far && right <= wide + far && bottom <= high + far, "{name} {wide} by {high}: {left} {top} {right} {bottom}");
            }
        }
        // Its numbers may be anything.
        for own in [-1e9, 0.0, 1e9] {
            let all: Vec<(String, f64)> = ["adj", "adj1", "adj2", "adj3", "adj4", "adj5", "adj6", "adj7", "adj8"].map(|name| (name.to_string(), own)).to_vec();
            let (forms, _) = crate::office::forms::named(name, &all, 100.0, 50.0).unwrap();
            assert!(forms.iter().all(|form| form.path.around(&mind::outline::Matrix::SAME).iter().all(|n| n.is_finite())), "{name} {own}");
        }
    }
}

#[test]
fn lines_have_heads() {
    let new = |inner: &str| says(&sized(&shape(&placed(0, 0, 1_270_000, 0, ""), &form("line"), &lined(inner)), 1_270_000, 0));
    let old = |stroke: &str| says(&older(&format!("<v:line from=\"0,0\" to=\"100pt,0\" strokeweight=\"1pt\"><v:stroke {stroke}/></v:line>")));
    for (dml, vml, stands) in [
        // Three times as wide and as long as a line of two points; the line ends within it.
        ("<a:tailEnd type=\"triangle\"/>", "endarrow=\"block\"", "| M0,0 L95.8,0 line=1,#000000 | M100,0 L94,3 L94,-3 Z #000000"),
        ("<a:headEnd type=\"stealth\" w=\"sm\" len=\"lg\"/>", "startarrow=\"classic\" startarrowwidth=\"narrow\" startarrowlength=\"long\"", "| M5,0 L100,0 line=1,#000000 | M0,0 L10,-2 L6,0 L10,2 Z #000000"),
        ("<a:tailEnd type=\"diamond\"/>", "endarrow=\"diamond\"", "| M0,0 L100,0 line=1,#000000 | M103,0 L100,3 L97,0 L100,-3 Z #000000"),
        ("<a:tailEnd type=\"arrow\"/>", "endarrow=\"open\"", "| M0,0 L100,0 line=1,#000000 | M93,3.5 L100,0 L93,-3.5 line=1,sharp,#000000"),
    ] {
        assert_eq!(new(dml), format!("100x0 {stands}"), "{dml}");
        assert_eq!(old(vml), format!("100x0 {stands}"), "{vml}");
    }
    let round = new("<a:headEnd type=\"oval\"/>");
    assert!(round.contains("| M3,0 C") && round.ends_with(" #000000"), "{round}");
    let _ = Head::Oval;
}

/// Lines across the text are as wide as they say, and stand where they say; one as wide as the text is a line of the document.
#[test]
fn lines_across_the_text() {
    let line = |says: &str| older(&format!("<v:rect id=\"_x0000_i1025\" style=\"width:0;height:1.5pt\" o:hrstd=\"t\" o:hr=\"t\" {says} stroked=\"f\"/>"));
    let alone = |says: &str| { let document = opened(&holding(&format!("<w:p>{}</w:p>", line(says)))).unwrap(); (document.paragraphs[0].kind, figures(&document).first().map(|figure| said(figure))) };
    // 165 mm are 467.7 points.
    for says in ["", "o:hrpct=\"0\"", "o:hrpct=\"1000\" o:hralign=\"center\""] { assert_eq!(alone(says).0, Kind::Rule, "{says}"); }
    let of = |left: &str, right: &str| (Kind::Body, Some(format!("467.7x1.5 | M{left},0 L{right},0 L{right},1.5 L{left},1.5 Z #a0a0a0")));
    assert_eq!(alone("o:hrpct=\"500\""), of("0", "233.9"));
    assert_eq!(alone("o:hrpct=\"500\" o:hralign=\"center\" fillcolor=\"#a0a0a0\""), of("116.9", "350.8"));
    assert_eq!(alone("o:hrpct=\"250\" o:hralign=\"right\""), of("350.8", "467.7"));
    // Beside words it is a line of its own there.
    assert_eq!(says(&line("o:hrnoshade=\"t\"")), "467.7x1.5 | M0,0 L467.7,0 L467.7,1.5 L0,1.5 Z #000000");
}

/// What is not drawn is told, by the word for it; what is drawn whole is not.
#[test]
fn what_is_not_drawn_is_told() {
    let words = "<wps:txbx><w:txbxContent><w:p><w:r><w:t>said</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/>";
    let plain = shape(&whole(), &form("ellipse"), &lined(""));
    let known = "<v:rect style=\"width:100pt;height:50pt\" filled=\"f\" strokeweight=\"1pt\"/>";
    let either = |new: &str| format!("<w:r><mc:AlternateContent {NAMES}><mc:Choice Requires=\"wps\">{}</mc:Choice><mc:Fallback><w:pict>{known}</w:pict></mc:Fallback></mc:AlternateContent></w:r>", new.strip_prefix("<w:r>").unwrap().strip_suffix("</w:r>").unwrap());
    for (drawn, there, told) in [
        (newer(&plain), true, None), (newer(&plain.replace("<wps:bodyPr/>", words)), true, None), (newer(&plain.replace("<wps:bodyPr/>", &words.replace("said", "so").replace("<wps:txbx>", "<wps:linkedTxbx id=\"1\" seq=\"1\"/><wps:txbx>"))), true, Some("frames")), (newer(&plain.replace("ellipse", "somethingNew")), false, Some("shapes")),
        (newer(&shape(&whole(), &form("rect"), "<a:blipFill/>")), false, Some("shapes")), (older("<v:shape style=\"width:9pt;height:9pt\"><v:textpath on=\"t\" string=\"WordArt\"/></v:shape>"), false, Some("shapes")),
        (newer("<pic:pic/>"), false, Some("shapes")), (newer(&shape(&whole(), &form("rect"), "")), true, None),
        // What stands beside it for programs that know less is drawn where the first is of a form not known here.
        (either(&newer(&plain)), true, None), (either(&newer(&plain.replace("ellipse", "somethingNew"))), true, None),
    ] {
        let document = opened(&holding(&body(&drawn))).unwrap();
        assert_eq!(!figures(&document).is_empty(), there, "{drawn}");
        let left = crate::files::unshown(&document);
        assert_eq!(left.iter().map(|(what, _)| what.as_str()).collect::<Vec<_>>(), told.into_iter().collect::<Vec<_>>(), "{drawn}");
        // The file has it as it was, whatever else is changed.
        let mut other = document.clone();
        other.paragraphs[0].kind = Kind::Heading(1);
        let written = made(&other);
        assert_eq!(written.lost, None);
        assert!(part(&written.bytes, "word/document.xml").contains(&drawn), "{drawn}");
        let again = opened(&written.bytes).unwrap();
        assert_eq!(figures(&again), figures(&document), "{drawn}");
    }
    assert_eq!(says(&either(&newer(&plain.replace("ellipse", "somethingNew")))), format!("{RECT} line=1,#000000"));
}

/// What the file says is not to be shown is not drawn and takes no room, and nobody is told that it is missing; the file keeps it (000-APP-0417).
#[test]
fn what_is_hidden_is_not_drawn() {
    let rect = shape(&whole(), &form("rect"), &lined(""));
    let anchored = |drawn: String| drawn.replace("wp:inline", "wp:anchor").replace("<wp:extent", "<wp:positionH relativeFrom=\"column\"><wp:posOffset>360000</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>720000</wp:posOffset></wp:positionV><wp:wrapTopAndBottom/><wp:extent");
    let hidden = |drawn: String| drawn.replace("name=\"one\"/>", "name=\"one\" hidden=\"1\"/>");
    let old = |more: &str, tail: &str| older(&format!("<v:rect style=\"position:absolute;margin-left:10mm;margin-top:20mm;width:100pt;height:50pt{more}\" strokeweight=\"1pt\">{tail}</v:rect>"));
    let boxed = "<v:textbox><w:txbxContent><w:p><w:r><w:t>unseen</w:t></w:r></w:p></w:txbxContent></v:textbox>";
    for (drawn, free) in [
        (hidden(newer(&rect)), false), (hidden(anchored(newer(&rect))), true), (old(";visibility:hidden", ""), true), (old(";visibility:hidden", boxed), true),
        // A box of words that could be changed here, were it shown.
        (hidden(anchored(newer(&wordy(&whole(), &lined(""), "", "unseen", "")))), true),
    ] {
        let document = opened(&holding(&body(&drawn))).unwrap();
        let all = figures(&document);
        assert_eq!(all.len(), 1, "{drawn}");
        assert!(all[0].parts.is_empty() && all[0].inner.is_empty() && all[0].whole, "{drawn}");
        assert_eq!(all[0].site.map(|site| site.wrap), free.then_some(Wrap::Over), "{drawn}");
        assert!(!document.things.iter().any(|thing| matches!(thing, Thing::Box(_))) && crate::files::unshown(&document).is_empty(), "{drawn}");
        assert!(!document.paragraphs.iter().any(|paragraph| paragraph.text().contains("unseen")), "{drawn}");
        let mut other = document.clone();
        other.paragraphs[0].kind = Kind::Heading(1);
        assert!(part(&made(&other).bytes, "word/document.xml").contains(&drawn), "{drawn}");
    }
    // The same that are shown.
    assert!(!figure(&anchored(newer(&rect))).unwrap().parts.is_empty() && !figure(&old(";visibility:visible", "")).unwrap().parts.is_empty());
    // One of a group.
    let of = |more: &str| says(&newer(&format!("<wpg:wgp><wpg:grpSpPr>{}</wpg:grpSpPr>{}{}</wpg:wgp>", whole(), rect.replace("<wps:cNvSpPr/>", &format!("<wps:cNvPr id=\"3\" name=\"\"{more}/><wps:cNvSpPr/>")), shape(&placed(0, 0, 127_000, 127_000, ""), &form("rect"), &lined("")))));
    let small = "M0,0 L10,0 L10,10 L0,10 Z line=1,#000000";
    assert_eq!((of(" hidden=\"0\""), of(" hidden=\"true\"")), (format!("{RECT} line=1,#000000 | {small}"), format!("100x50 | {small}")));
    let group = |more: &str| says(&older(&format!("<v:group style=\"width:100pt;height:50pt\" coordsize=\"100,50\"><v:rect style=\"left:0;top:0;width:100;height:50{more}\" filled=\"f\" strokeweight=\"1pt\"/><v:rect style=\"left:0;top:0;width:10;height:10\" filled=\"f\" strokeweight=\"1pt\"/></v:group>")));
    assert_eq!((group(""), group(";visibility:hidden")), (of(""), of(" hidden=\"1\"")));
    // A picture that is not to be shown is none of the text's own.
    let relations = part(&holding(""), "word/_rels/document.xml.rels").replace("</Relationships>", "<Relationship Id=\"rIdA\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/a.png\"/></Relationships>");
    let picture = newer(&format!("<pic:pic><pic:nvPicPr><pic:cNvPr id=\"2\" name=\"\"/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"rIdA\"/></pic:blipFill><pic:spPr>{}</pic:spPr></pic:pic>", whole()));
    let vml = |more: &str| older(&format!("<v:shape style=\"width:100pt;height:50pt{more}\"><v:imagedata r:id=\"rIdA\"/></v:shape>"));
    for (drawn, shown) in [(picture.clone(), true), (hidden(picture), false), (vml(""), true), (vml(";visibility:hidden"), false)] {
        let document = opened(&with(&holding(&body(&drawn)), &[("word/_rels/document.xml.rels", &relations), ("word/media/a.png", "a picture")])).unwrap();
        assert_eq!(document.things.iter().any(|thing| matches!(thing, Thing::Image { .. })), shown, "{drawn}");
        assert!(crate::files::unshown(&document).is_empty(), "{drawn}");
        assert!(part(&made(&document).bytes, "word/document.xml").contains(&drawn), "{drawn}");
    }
}

/// Files that are not as they should be: too deep, too many, too large, cut and changed anywhere.
#[test]
fn hostile_drawings_have_bounds() {
    let deep = |count: usize| format!("{}{}{}", "<v:group style=\"width:100;height:100\" coordsize=\"100,100\">".repeat(count), "<v:rect style=\"width:100;height:100\"/>", "</v:group>".repeat(count));
    let of = |inner: String| figure(&older(&inner.replacen("width:100;height:100", "width:100pt;height:100pt", 1)));
    assert!(of(deep(10)).is_some_and(|figure| figure.whole && figure.parts.len() == 1));
    assert!(of(deep(40)).is_none_or(|figure| !figure.whole && figure.parts.is_empty()));
    let many = of(format!("<v:group style=\"width:100;height:100\" coordsize=\"100,100\">{}</v:group>", "<v:rect style=\"width:100;height:100\"/>".repeat(5000))).unwrap();
    assert!(!many.whole && many.parts.len() == 4000, "{}", many.parts.len());
    for size in ["1e300", "-5", "NaN", "inf", "1e9"] { if let Some(figure) = figure(&older(&format!("<v:oval style=\"width:{size}pt;height:{size}pt;rotation:{size}\"/>"))) { assert!(figure.wide <= FAR && figure.high <= FAR); } }
    let sound = [
        newer(&shape(&whole(), &form("star5"), &lined("<a:tailEnd type=\"triangle\"/>"))),
        sized(&format!("<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr>{}</wpg:grpSpPr>{}</wpg:wgp>", placed(5, 5, 900, 900, " rot=\"77\""), shape(&whole(), "<a:custGeom><a:gdLst><a:gd name=\"q\" fmla=\"at2 w h\"/></a:gdLst><a:pathLst><a:path w=\"7\" h=\"8\"><a:moveTo><a:pt x=\"1\" y=\"q\"/></a:moveTo><a:arcTo wR=\"3\" hR=\"4\" stAng=\"5\" swAng=\"q\"/></a:path></a:pathLst></a:custGeom>", &lined(""))), 900, 900),
        older("<v:shapetype id=\"k\" coordsize=\"21600,21600\" adj=\"77,,3\" path=\"m@0,l,21600r21600,wr1,2,3,4,@1,6,7,8qx1,2qb3,4,5,6xnfnse\"><v:formulas><v:f eqn=\"prod #0 3 width\"/><v:f eqn=\"atan2 @0 #2\"/></v:formulas></v:shapetype><v:shape type=\"#k\" style=\"width:100pt;height:50pt;flip:x\"><v:stroke dashstyle=\"dot\" startarrow=\"oval\"/></v:shape>"),
    ];
    for seed in 0..random::rounds(600) {
        let mut dice = random::Dice(seed);
        let mut text = sound[dice.roll(sound.len())].clone();
        // Only what is within it is changed: the file stays one.
        let from = text.find('=').unwrap();
        for _ in 0..1 + dice.roll(4) {
            let at = from + dice.roll(text.len() - 40 - from);
            let Some(end) = text[at..].find(['"', ' ', ',', '@']).map(|end| at + end) else { continue };
            if !text.is_char_boundary(at) || text[at..end].contains(['<', '>', '=']) { continue; }
            text.replace_range(at..end, dice.one(&["0", "-1", "99999999999", "1e308", "@0", "NaN", "", ",,,", "x", "-0.00001", "wr", "4294967296"]));
        }
        if let Some(figure) = opened(&holding(&body(&text))).ok().and_then(|document| figures(&document).pop()) {
            assert!((0..=FAR).contains(&figure.wide) && (0..=FAR).contains(&figure.high), "seed {seed}");
            for step in figure.parts.iter().flat_map(|part| &part.steps) { let all: &[i32] = match step { Step::Move(p) => p, Step::Line(p) => p, Step::Curve(p) => p, Step::Close => &[] }; assert!(all.iter().all(|n| (-FAR..=FAR).contains(n)), "seed {seed}"); }
        }
    }
}

fn paragraph(words: &str) -> String { format!("<w:p><w:r><w:t>{words}</w:t></w:r></w:p>") }
/// A shape with these words in it: its looks, what is said of the words' colour, and how they stand.
fn wordy(place: &str, look: &str, style: &str, words: &str, body: &str) -> String { shape(place, &form("rect"), look).replace("<wps:bodyPr/>", &format!("{style}<wps:txbx><w:txbxContent>{words}</w:txbxContent></wps:txbx><wps:bodyPr{body}/>")) }

/// Words in shapes stand where the file has them, and are as it says.
#[test]
fn words_in_shapes_are_read() {
    let none = "<a:noFill/><a:ln><a:noFill/></a:ln>";
    let of = |drawn: &str| { let figure = figure(drawn).unwrap(); assert!(figure.whole, "{drawn}"); holds(&figure) };
    let white = "<wps:style><a:lnRef idx=\"0\"/><a:fillRef idx=\"0\"/><a:effectRef idx=\"0\"/><a:fontRef idx=\"minor\"><a:schemeClr val=\"lt1\"/></a:fontRef></wps:style>";
    let one = |look: &str, style: &str, body: &str| of(&newer(&format!("<wpg:wgp>{}</wpg:wgp>", wordy(&whole(), look, style, &paragraph("said"), body))));
    assert_eq!(one(none, "", ""), ["0 0,0,100,50 said [13, 25, 13, 25] Top"]);
    // Their colour is that of the shape where they say none; its ground is behind them.
    let blue = format!("{}<a:ln><a:noFill/></a:ln>", solid("0000FF"));
    assert_eq!(one(&blue, white, " lIns=\"0\" anchor=\"ctr\""), ["1 0,0,100,50 said#ffffff [13, 25, 13, 0] Middle on #0000ff"]);
    // From above down, from below up, and in lines as long as their words.
    assert_eq!(one(none, "", " vert=\"vert\" anchor=\"b\""), ["0 25,-25,50,100@900 said [25, 13, 25, 13] Bottom"]);
    assert_eq!(one(none, "", " vert=\"vert270\" wrap=\"none\""), ["0 25,-25,50,100@2700 said [25, 13, 25, 13] Top ^"]);
    // They turn with their shape or stay upright; a shape that is upside down has them so too, and a mirrored one does not mirror them.
    let turned = |more: &str, body: &str| of(&newer(&format!("<wpg:wgp>{}</wpg:wgp>", wordy(&placed(0, 0, 1_270_000, 635_000, more), none, "", &paragraph("said"), body))));
    assert_eq!(turned(" rot=\"2700000\"", ""), ["0 0,0,100,50@450 said [13, 25, 13, 25] Top"]);
    assert_eq!(turned(" rot=\"2640000\"", " upright=\"1\""), ["0 0,0,100,50 said [13, 25, 13, 25] Top"]);
    assert_eq!(turned(" rot=\"5400000\"", " upright=\"1\""), ["0 25,-25,50,100 said [13, 25, 13, 25] Top"]);
    assert_eq!(turned(" flipV=\"1\"", ""), ["0 0,0,100,50@1800 said [13, 25, 13, 25] Top"]);
    assert_eq!(turned(" flipV=\"1\" rot=\"10800000\"", ""), ["0 0,0,100,50 said [13, 25, 13, 25] Top"]);
    assert_eq!(turned(" flipH=\"1\"", ""), ["0 0,0,100,50 said [13, 25, 13, 25] Top"]);
    // In an ellipse they stand within its line.
    assert_eq!(of(&newer(&format!("<wpg:wgp>{}</wpg:wgp>", wordy(&whole(), none, "", &paragraph("said"), "").replace("\"rect\"", "\"ellipse\"")))), ["0 14.6,7.3,70.7,35.4 said [13, 25, 13, 25] Top"]);
    // A group within one that is half as large as it says: the place is, the words are not made smaller.
    let deep = format!("<wpg:wgp><wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"2540000\" cy=\"1270000\"/></a:xfrm></wpg:grpSpPr>{}{}</wpg:wgp>", wordy(&placed(0, 0, 1_270_000, 635_000, ""), &blue, "", &paragraph("one"), ""), wordy(&placed(1_270_000, 635_000, 1_270_000, 635_000, ""), none, "", &(paragraph("two") + &paragraph("three")), ""));
    assert_eq!(of(&newer(&deep)), ["1 0,0,50,25 one [13, 25, 13, 25] Top on #0000ff", "1 50,25,50,25 two/three [13, 25, 13, 25] Top"]);
    // What a control has that leads to a field of the file is there as what it shows.
    let bound = "<w:sdt><w:sdtPr><w:dataBinding w:xpath=\"/a\"/><w:text/></w:sdtPr><w:sdtContent><w:p><w:r><w:t>bound</w:t></w:r></w:p></w:sdtContent></w:sdt>";
    assert_eq!(of(&newer(&format!("<wpg:wgp>{}</wpg:wgp>", wordy(&whole(), none, "", bound, "")))), ["0 0,0,100,50 bound [13, 25, 13, 25] Top"]);
}

/// The words of the older way: in a group, from above down, and upright in a shape that is turned.
#[test]
fn words_of_the_older_way_are_read() {
    let of = |drawn: &str| { let figure = figure(&older(drawn)).unwrap(); assert!(figure.whole, "{drawn}"); holds(&figure) };
    let one = |style: &str, place: &str, inset: &str| of(&format!("<v:group style=\"width:100pt;height:50pt\" coordsize=\"1000,500\"><v:rect style=\"position:absolute;left:0;top:0;width:500;height:250;{style}\" stroked=\"f\"{place}><v:textbox{inset}><w:txbxContent>{}</w:txbxContent></v:textbox></v:rect></v:group>", paragraph("said")));
    assert_eq!(one("", "", ""), ["1 0,0,50,25 said [13, 25, 13, 25] Top on #ffffff"]);
    assert_eq!(one("v-text-anchor:middle", " filled=\"f\"", " inset=\"0,10pt,1mm,0\""), ["0 0,0,50,25 said [35, 10, 0, 0] Middle"]);
    assert_eq!(one("rotation:90", " filled=\"f\"", ""), ["0 12.5,-12.5,25,50 said [13, 25, 13, 25] Top"]);
    assert_eq!(one("", " filled=\"f\"", " style=\"layout-flow:vertical\""), ["0 12.5,-12.5,25,50@900 said [25, 13, 25, 13] Top"]);
    assert_eq!(one("", " filled=\"f\"", " style=\"layout-flow:vertical;mso-layout-flow-alt:bottom-to-top\""), ["0 12.5,-12.5,25,50@2700 said [25, 13, 25, 13] Top"]);
}

/// Words that the drawing language says itself: how large they are, their colour, which is not that of the line around them, and what a
/// list has for them.
#[test]
fn words_of_the_drawing_language_are_read() {
    let line = "<a:ln w=\"9000\"><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill></a:ln>";
    let text = format!("<a:txBody><a:bodyPr wrap=\"square\" anchor=\"b\"/><a:lstStyle><a:lvl1pPr algn=\"r\"><a:defRPr sz=\"1400\" i=\"1\"/></a:lvl1pPr></a:lstStyle><a:p><a:pPr algn=\"ctr\"/><a:r><a:rPr sz=\"3200\" b=\"1\" cap=\"all\">{line}{}</a:rPr><a:t>one &amp; two</a:t></a:r></a:p><a:p><a:pPr><a:buChar char=\"•\"/></a:pPr><a:r><a:rPr/><a:t>three</a:t></a:r><a:br/><a:r><a:rPr/><a:t>four</a:t></a:r></a:p></a:txBody>", solid("FF0000"));
    let drawn = |wide: i64| {
        let one = shape(&placed(0, 0, 2_540_000, 1_270_000, ""), &form("rect"), "<a:noFill/><a:ln><a:noFill/></a:ln>").replace("wps:", "a:").replace("</a:wsp>", &format!("<a:txSp>{text}</a:txSp></a:sp>")).replace("<a:wsp>", "<a:sp>");
        figure(&sized(&format!("<lc:lockedCanvas xmlns:lc=\"locked\"><a:nvGrpSpPr/><a:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"2540000\" cy=\"1270000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"2540000\" cy=\"1270000\"/></a:xfrm></a:grpSpPr>{one}</lc:lockedCanvas>"), wide, wide / 2)).unwrap()
    };
    // What is there half as large has words half as large.
    for (wide, sizes, room) in [(2_540_000, [640, 280], "[13, 25, 13, 25]"), (1_270_000, [320, 140], "[6, 13, 6, 13]")] {
        let figure = drawn(wide);
        assert!(figure.whole);
        assert_eq!(holds(&figure), [format!("0 0,0,{},{} ONE & TWO#ff0000/• three{}four {room} Bottom", wide / 12_700, wide / 25_400, HARD)]);
        let Inside::Words(words) = &figure.inner[0].what else { panic!() };
        let said: Vec<(u16, bool, bool, Align)> = words.of.paragraphs.iter().filter(|p| p.within.contains(&Frame::Box(words.id))).map(|p| { let look = p.rich.runs[0].look; (look.size.unwrap_or(words.of.styles.manner(p).size), look.marks & STRONG != 0, look.marks & EMPHASIS != 0, words.of.styles.align(p)) }).collect();
        assert_eq!(said, [(sizes[0], true, true, Align::Centre), (sizes[1], false, true, Align::Right)]);
    }
}

/// Pictures in groups: where they are and what is cut off them, those that are the ground of a shape, and what cannot be shown.
#[test]
fn pictures_among_shapes_are_read() {
    let empty = holding("");
    let relations = part(&empty, "word/_rels/document.xml.rels").replace("</Relationships>", "<Relationship Id=\"rIdA\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/a.png\"/><Relationship Id=\"rIdB\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/b.tif\"/></Relationships>");
    let of = |drawn: &str| {
        let bytes = with(&holding(&body(drawn)), &[("word/_rels/document.xml.rels", &relations), ("word/media/a.png", "a picture"), ("word/media/b.tif", "another")]);
        let mut all = figures(&opened(&bytes).unwrap());
        assert!(all.len() < 2);
        all.pop().map(|figure| (holds(&figure), figure.parts.len(), figure.whole))
    };
    let pose = |cut: [u16; 4], mirrored: bool, turn: u16| format!("{:?}", (cut, mirrored, turn));
    let plain = pose([0; 4], false, 0);
    let picture = |id: &str, place: &str, more: &str| format!("<wpg:wgp><pic:pic><pic:nvPicPr/><pic:blipFill><a:blip r:embed=\"{id}\"/>{more}<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr>{place}{}</pic:spPr></pic:pic></wpg:wgp>", form("rect"));
    let there = placed(127_000, 127_000, 254_000, 254_000, "");
    assert_eq!(of(&newer(&picture("rIdA", &there, ""))), Some((vec![format!("0 10,10,20,20 word/media/a.png {plain}")], 0, true)));
    let turned = placed(127_000, 127_000, 254_000, 254_000, " rot=\"5400000\" flipH=\"1\"");
    assert_eq!(of(&newer(&picture("rIdA", &turned, "<a:srcRect l=\"10000\" r=\"25000\"/>"))), Some((vec![format!("0 10,10,20,20 word/media/a.png {}", pose([0, 250, 0, 100], true, 900))], 0, true)));
    // One of a kind that is not shown here, and one that is not there.
    assert_eq!(of(&newer(&picture("rIdB", &there, ""))), None);
    assert_eq!(of(&newer(&picture("rIdC", &there, ""))), None);
    // The ground of a shape, whose line is before it.
    let filled = |name: &str| newer(&format!("<wpg:wgp>{}</wpg:wgp>", shape(&there, &form(name), &format!("<a:blipFill><a:blip r:embed=\"rIdA\"/><a:stretch><a:fillRect/></a:stretch></a:blipFill><a:ln w=\"12700\">{}</a:ln>", solid("000000")))));
    assert_eq!(of(&filled("rect")), Some((vec![format!("0 10,10,20,20 word/media/a.png {plain}")], 1, true)));
    assert_eq!(of(&filled("ellipse")), Some((vec![], 1, false)));
    // The older way.
    let old = older("<v:group style=\"width:100pt;height:50pt\" coordsize=\"1000,500\"><v:shape style=\"position:absolute;left:100;top:100;width:200;height:200\" stroked=\"f\" filled=\"f\"><v:imagedata r:id=\"rIdA\" cropleft=\".1\"/></v:shape></v:group>");
    assert_eq!(of(&old), Some((vec![format!("0 10,10,20,20 word/media/a.png {}", pose([0, 0, 0, 100], false, 0))], 0, true)));
}

/// What another program made there has a picture, which is shown as large as the file says, and as far down as the run that it is in; what
/// has none is not drawn.
#[test]
fn objects_show_the_picture_that_they_have() {
    let empty = holding("");
    let relations = part(&empty, "word/_rels/document.xml.rels").replace("</Relationships>", "<Relationship Id=\"rIdA\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/a.wmf\"/></Relationships>");
    let bytes = |look: &str, style: &str, inner: &str| {
        let object = format!("<w:r>{look}<w:object w:dxaOrig=\"3000\" w:dyaOrig=\"1000\" {NAMES}><v:shapetype id=\"_x0000_t75\" coordsize=\"21600,21600\" filled=\"f\" stroked=\"f\"/><v:shape type=\"#_x0000_t75\" style=\"{style}\" o:ole=\"\">{inner}</v:shape><o:OLEObject Type=\"Embed\" ProgID=\"Equation.3\" r:id=\"rIdB\"/></w:object></w:r>");
        with(&holding(&body(&object)), &[("word/_rels/document.xml.rels", &relations), ("word/media/a.wmf", "a picture")])
    };
    let of = |look: &str, style: &str, inner: &str| figures(&opened(&bytes(look, style, inner)).unwrap()).pop().map(|figure| (holds(&figure), [figure.wide, figure.high, figure.lower].map(point).join(" "), figure.whole));
    let picture = "<v:imagedata r:id=\"rIdA\" o:title=\"\"/>";
    let plain = format!("{:?}", ([0; 4], false, 0));
    let shown = |place: &str, sides: &str| Some((vec![format!("0 0,0,{place} word/media/a.wmf {plain}")], sides.into(), true));
    assert_eq!(of("", "width:100pt;height:50pt", picture), shown("100,50", "100 50 0"));
    // Its run says how far up it is, in halves of a point: no farther than it is high.
    assert_eq!(of("<w:rPr><w:b/><w:position w:val=\"-24\"/></w:rPr>", "width:100pt;height:50pt", picture), shown("100,50", "100 50 12"));
    assert_eq!(of("<w:rPr><w:position w:val=\"7\"/></w:rPr>", "width:100pt;height:50pt", picture), shown("100,50", "100 50 -3.5"));
    assert_eq!(of("<w:rPr><w:position w:val=\"-2000\"/></w:rPr>", "width:100pt;height:50pt", picture), shown("100,50", "100 50 50"));
    // That is seen, so nothing is told of it; of words that say it something is.
    let down = "<w:rPr><w:position w:val=\"-24\"/></w:rPr>";
    let told = |bytes: &[u8]| crate::files::unshown(&opened(bytes).unwrap()).len();
    assert_eq!((told(&bytes(down, "width:100pt;height:50pt", picture)), told(&holding(&body(&format!("<w:r>{down}<w:t>words</w:t></w:r>"))))), (0, 1));
    // As large as it was made, if nothing else is said.
    assert_eq!(of("", "", picture), shown("150,50", "150 50 0"));
    assert_eq!(of("", "width:100pt;height:50pt", ""), None);
    // All of it stays in the file, and in what is kept of a document that is not saved.
    let file = bytes("<w:rPr><w:position w:val=\"-24\"/></w:rPr>", "width:100pt;height:50pt", picture);
    let mut document = opened(&file).unwrap();
    let (again, _) = crate::packed::unpack(&crate::packed::pack(&document, Place::default())).unwrap();
    assert_eq!(figures(&again), figures(&document));
    document.paragraphs[0].rich.push("more", Look::default());
    let out = made(&document).bytes;
    assert!(part(&out, "word/document.xml").contains("more"));
    let object = |file: &[u8]| { let text = part(file, "word/document.xml"); let from = text.find("<w:object").unwrap(); text[from..text.find("</w:object>").unwrap()].to_string() };
    assert_eq!(object(&out), object(&file));
}

/// Shapes in the words of shapes are drawn as well, down to so many; those of a head lead where its part does.
#[test]
fn words_in_shapes_can_have_shapes_themselves() {
    let none = "<a:noFill/><a:ln><a:noFill/></a:ln>";
    let group = |words: &str| newer(&format!("<wpg:wgp>{}</wpg:wgp>", wordy(&whole(), none, "", words, "")));
    fn depth(figure: &Figure) -> usize { 1 + figure.documents().flat_map(|document| figures(document)).map(|inner| depth(&inner)).max().unwrap_or(0) }
    for (deep, drawn, whole) in [(0, 1, true), (1, 2, true), (3, 4, true), (4, 5, false), (9, 5, false)] {
        let mut words = paragraph("innermost");
        for _ in 0..deep { words = format!("<w:p>{}</w:p>", group(&words)); }
        let document = opened(&holding(&body(&group(&words)))).unwrap();
        let figure = figures(&document).pop().unwrap();
        fn all_whole(figure: &Figure) -> bool { figure.whole && figure.documents().flat_map(|document| figures(document)).all(|inner| all_whole(&inner)) }
        assert_eq!((depth(&figure), all_whole(&figure)), (drawn, whole), "{deep}");
        // What is kept of it is read again.
        let (again, _) = crate::packed::unpack(&crate::packed::pack(&document, Place::default())).unwrap();
        assert_eq!(figures(&again), figures(&document), "{deep}");
    }
}
/// What stands in the shapes of a page's head leads where the head's own part does, not where the text does.
#[test]
fn words_in_the_shapes_of_a_head_lead_from_there() {
    let none = "<a:noFill/><a:ln><a:noFill/></a:ln>";
    let kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let picture = "<w:p><w:r><w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"><wp:extent cx=\"127000\" cy=\"127000\"/><wp:docPr id=\"1\" name=\"one\"/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"pic\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:blipFill><a:blip r:embed=\"rIdA\"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>";
    let group = newer(&format!("<wpg:wgp>{}</wpg:wgp>", wordy(&whole(), none, "", picture, "")));
    let bytes = holding(&body(&group));
    let text = part(&bytes, "word/document.xml");
    let at = text.rfind("<w:sectPr").unwrap();
    let at = at + text[at..].find('>').unwrap() + 1;
    let text = [&text[..at], "<w:headerReference w:type=\"default\" r:id=\"rIdH\"/>", &text[at..]].concat();
    let lead = |id: &str, what: &str, to: &str| format!("<Relationship Id=\"{id}\" Type=\"{kind}/{what}\" Target=\"{to}\"/>");
    let relations = part(&bytes, "word/_rels/document.xml.rels").replace("</Relationships>", &format!("{}{}</Relationships>", lead("rIdH", "header", "header1.xml"), lead("rIdA", "image", "media/of-the-text.png")));
    let head = format!("<w:hdr {}>{}</w:hdr>", &text[text.find("xmlns").unwrap()..text.find("<w:body>").unwrap() - 1], body(&group));
    let own = format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{}</Relationships>", lead("rIdA", "image", "media/of-the-head.png"));
    let types = part(&bytes, "[Content_Types].xml").replace("</Types>", "<Override PartName=\"/word/header1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/></Types>");
    let document = opened(&with(&bytes, &[("word/document.xml", &text), ("word/_rels/document.xml.rels", &relations), ("word/header1.xml", &head), ("word/_rels/header1.xml.rels", &own), ("[Content_Types].xml", &types), ("word/media/of-the-text.png", "a picture"), ("word/media/of-the-head.png", "another")])).unwrap();
    let all: Vec<String> = figures(&document).iter().flat_map(|figure| figure.documents().flat_map(|inner| inner.things.iter().filter_map(|thing| match thing { Thing::Image { from, .. } => Some(from.clone()), _ => None })).collect::<Vec<_>>()).collect();
    assert_eq!(all, ["word/media/of-the-text.png", "word/media/of-the-head.png"]);
}
