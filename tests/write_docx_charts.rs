//! Charts of `.docx` files (000-APP-0413), for tests/write_docx_host.rs: how their numbers stand at their axes, what is said of them, and
//! what is kept of files that are not as they should be.
use super::figured::{body, figures, form, holds, placed, point, said, shape, sized, solid};
use super::*;
use crate::figure::{Figure, Inside, Part, Step, FAR, POINT};
use crate::office::charts::{plain, written};
use std::rc::Rc;

const KIND: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const SPACES: &str = "xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
const BARE: &str = "<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>";
/// The plot of a chart of 200 by 100 points goes from 20 to 180 and from 10 to 90.
const INNER: &str = "<c:layout><c:manualLayout><c:layoutTarget val=\"inner\"/><c:xMode val=\"edge\"/><c:yMode val=\"edge\"/><c:x val=\"0.1\"/><c:y val=\"0.1\"/><c:w val=\"0.8\"/><c:h val=\"0.8\"/></c:manualLayout></c:layout>";

/// A text with a chart of 200 by 100 points, and the other parts that it leads to.
fn holding_it(chart: &str, more: &[(&str, &str)]) -> Vec<u8> {
    let bytes = holding(&body(&sized(&format!("<c:chart {SPACES} r:id=\"rIdC\"/>"), 2_540_000, 1_270_000)));
    let relations = part(&bytes, "word/_rels/document.xml.rels").replace("</Relationships>", &format!("<Relationship Id=\"rIdC\" Type=\"{KIND}/chart\" Target=\"charts/chart1.xml\"/></Relationships>"));
    with(&bytes, &[&[("word/_rels/document.xml.rels", relations.as_str()), ("word/charts/chart1.xml", chart)], more].concat())
}
fn figure(chart: &str) -> Option<Rc<Figure>> { figures(&opened(&holding_it(chart, &[])).unwrap()).pop() }
/// A chart without a title, a legend and a frame.
fn space(plot: &str, more: &str) -> String { format!("<c:chartSpace {SPACES}><c:chart><c:autoTitleDeleted val=\"1\"/><c:plotArea>{INNER}{plot}</c:plotArea>{more}</c:chart>{BARE}</c:chartSpace>") }
fn points(all: &[&str]) -> String { format!("<c:ptCount val=\"{}\"/>{}", all.len(), all.iter().enumerate().filter(|(_, one)| !one.is_empty()).map(|(nth, one)| format!("<c:pt idx=\"{nth}\"><c:v>{one}</c:v></c:pt>")).collect::<String>()) }
fn series(nth: usize, names: &[&str], values: &[&str], more: &str) -> String {
    format!("<c:ser><c:idx val=\"{nth}\"/><c:order val=\"{nth}\"/><c:tx><c:strRef><c:f>S</c:f><c:strCache>{}</c:strCache></c:strRef></c:tx>{more}<c:cat><c:strRef><c:strCache>{}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:formatCode>General</c:formatCode>{}</c:numCache></c:numRef></c:val></c:ser>", points(&[["First", "Second", "Third"][nth % 3]]), points(names), points(values))
}
/// An axis of names and one of numbers, without lines; `at`: where they are; `more`: what the second says besides.
fn axes(at: [&str; 2], scale: &str, more: &str) -> String {
    let one = |kind: &str, id: u8, at: &str, scale: &str, more: &str| format!("<c:{kind}><c:axId val=\"{id}\"/><c:scaling>{scale}</c:scaling><c:delete val=\"0\"/><c:axPos val=\"{at}\"/><c:majorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/>{BARE}<c:crossAx val=\"{}\"/>{more}</c:{kind}>", 3 - id);
    one("catAx", 1, at[0], "", "") + &one("valAx", 2, at[1], scale, more)
}
const IDS: &str = "<c:axId val=\"1\"/><c:axId val=\"2\"/>";
const UPRIGHT: [&str; 2] = ["b", "l"];
fn scale(from: f64, to: f64) -> String { format!("<c:max val=\"{to}\"/><c:min val=\"{from}\"/>") }

/// What is drawn of a chart but its words, in words.
fn outlines(chart: &str) -> Vec<String> { said(&figure(chart).unwrap()).split(" | ").skip(1).map(String::from).collect() }
/// Its words, and where their middle is.
fn words(chart: &str) -> Vec<String> {
    figure(chart).unwrap().inner.iter().map(|one| match &one.what {
        Inside::Words(words) => {
            let own: Vec<&str> = words.of.paragraphs.iter().filter(|paragraph| paragraph.within.contains(&Frame::Box(words.id)) && paragraph.kind != Kind::Kept).map(|paragraph| paragraph.rich.text.as_str()).collect();
            let [left, top, wide, high] = words.place.map(|n| f64::from(n) / f64::from(POINT));
            format!("{}@{:.0},{:.0}{}", own.join("/"), left + wide / 2.0, top + high / 2.0, if words.turn > 0 { format!("@{}", words.turn) } else { String::new() })
        }
        Inside::Picture { .. } => panic!("a picture"),
    }).collect()
}
fn bare_words(chart: &str) -> Vec<String> { words(chart).into_iter().map(|one| one.split('@').next().unwrap().into()).collect() }

/// Each bar is as high as its number, in the middle of its place; those of several series beside each other, on each other, as parts of
/// all, and lying.
#[test]
fn bars_stand_at_their_axes() {
    let bars = |says: &str, all: &str, at: [&str; 2], from: f64, to: f64| space(&format!("<c:barChart><c:barDir val=\"{}\"/>{says}{all}{IDS}</c:barChart>{}", if at == UPRIGHT { "col" } else { "bar" }, axes(at, &scale(from, to), "<c:majorUnit val=\"2\"/>")), "");
    let one = bars("<c:gapWidth val=\"100\"/>", &series(0, &["a", "b"], &["1", "3"], ""), UPRIGHT, 0.0, 4.0);
    assert_eq!(outlines(&one), ["M40,70 L80,70 L80,90 L40,90 Z M120,30 L160,30 L160,90 L120,90 Z #4472c4"]);
    assert_eq!(words(&one), ["a@60,100", "b@140,100", "0@13,90", "2@13,50", "4@13,10"]);
    // Two beside each other have room together, and what is over each other less of it.
    let two = |more: &str| series(0, &["a"], &["1"], "") + &series(1, &["a"], &["-1"], more);
    assert_eq!(outlines(&bars("<c:gapWidth val=\"200\"/>", &two(""), UPRIGHT, -2.0, 2.0)), ["M60,30 L100,30 L100,50 L60,50 Z #4472c4", "M100,50 L140,50 L140,70 L100,70 Z #ed7d31"]);
    assert_eq!(outlines(&bars("<c:gapWidth val=\"100\"/><c:overlap val=\"100\"/>", &two(""), UPRIGHT, -2.0, 2.0)), ["M60,30 L140,30 L140,50 L60,50 Z #4472c4", "M60,50 L140,50 L140,70 L60,70 Z #ed7d31"]);
    // On each other: what is less than nothing goes down from it.
    let three = series(0, &["a"], &["1"], "") + &series(1, &["a"], &["-1"], "") + &series(2, &["a"], &["2"], "");
    let summed = bars("<c:grouping val=\"stacked\"/><c:gapWidth val=\"100\"/><c:overlap val=\"100\"/>", &three, UPRIGHT, -4.0, 4.0);
    assert_eq!(outlines(&summed), ["M60,40 L140,40 L140,50 L60,50 Z #4472c4", "M60,50 L140,50 L140,60 L60,60 Z #ed7d31", "M60,20 L140,20 L140,40 L60,40 Z #a5a5a5"]);
    let shared = space(&format!("<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"percentStacked\"/><c:gapWidth val=\"100\"/><c:overlap val=\"100\"/>{}{}{IDS}</c:barChart>{}", series(0, &["a"], &["1"], ""), series(1, &["a"], &["3"], ""), axes(UPRIGHT, "", "<c:majorUnit val=\"0.5\"/>")), "");
    assert_eq!(outlines(&shared), ["M60,70 L140,70 L140,90 L60,90 Z #4472c4", "M60,10 L140,10 L140,70 L60,70 Z #ed7d31"]);
    assert_eq!(bare_words(&shared), ["a", "0%", "50%", "100%"]);
    // Lying ones: the first is the lowest.
    let lying = bars("<c:gapWidth val=\"100\"/>", &series(0, &["a", "b"], &["1", "3"], ""), ["l", "b"], 0.0, 4.0);
    assert_eq!(outlines(&lying), ["M20,60 L60,60 L60,80 L20,80 Z M20,20 L140,20 L140,40 L20,40 Z #4472c4"]);
    assert_eq!(words(&lying), ["a@13,70", "b@13,30", "0@20,100", "2@100,100", "4@180,100"]);
    // A bar and a slice can look otherwise, and the others as the series does.
    let looks = format!("<c:spPr>{}</c:spPr><c:dPt><c:idx val=\"1\"/><c:spPr>{}</c:spPr></c:dPt>", solid("112233"), solid("445566"));
    let all: Vec<String> = outlines(&bars("", &series(0, &["a", "b"], &["1", "3"], &looks), UPRIGHT, 0.0, 4.0)).iter().map(|one| one.split('#').nth(1).unwrap().into()).collect();
    assert_eq!(all, ["112233", "445566"]);
}

/// Lines go from number to number, and where one is missing as the file says; areas are closed below.
#[test]
fn lines_and_areas_go_through_their_numbers() {
    let line = "<c:spPr><a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"010203\"/></a:solidFill></a:ln></c:spPr>";
    let of = |kind: &str, values: &[&str], gaps: &str| space(&format!("<c:{kind}>{}{IDS}</c:{kind}>{}", series(0, &["a", "b", "c", "d"], values, line), axes(UPRIGHT, &scale(0.0, 4.0), "")), gaps);
    assert_eq!(outlines(&of("lineChart", &["1", "3", "2", "4"], "")), ["M40,70 L80,30 L120,50 L160,10 line=1,#010203"]);
    assert_eq!(outlines(&of("lineChart", &["1", "3", "", "4"], "")), ["M40,70 L80,30 line=1,#010203"]);
    assert_eq!(outlines(&of("lineChart", &["1", "3", "", "4"], "<c:dispBlanksAs val=\"span\"/>")), ["M40,70 L80,30 L160,10 line=1,#010203"]);
    assert_eq!(outlines(&of("lineChart", &["1", "3", "", "4"], "<c:dispBlanksAs val=\"zero\"/>")), ["M40,70 L80,30 L120,90 L160,10 line=1,#010203"]);
    let area = outlines(&of("areaChart", &["1", "3", "2", "4"], ""));
    assert!(area[0].starts_with("M") && area[0].contains("L80,30 L120,50 L160,10") && area[0].contains("160,90") && area[0].contains("Z"), "{area:?}");
    // Between the ticks, or at them.
    let at = of("lineChart", &["1", "3", "2", "4"], "").replace("<c:crossAx val=\"1\"/>", "<c:crossAx val=\"1\"/><c:crossBetween val=\"midCat\"/>");
    assert_eq!(outlines(&at), ["M20,70 L73.3,30 L126.7,50 L180,10 line=1,#010203"]);
    // Round ones go through the same numbers.
    let round = of("lineChart", &["1", "3", "2", "4"], "").replace("</c:val></c:ser>", "</c:val><c:smooth val=\"1\"/></c:ser>");
    let steps = figure(&round).unwrap().parts[0].steps.clone();
    let ends: Vec<[i32; 2]> = steps.iter().map(|step| match step { Step::Move(at) | Step::Line(at) => *at, Step::Curve([.., x, y]) => [*x, *y], Step::Close => panic!("closed") }).map(|at| at.map(|n| (f64::from(n) / f64::from(POINT)).round() as i32)).collect();
    assert_eq!(ends, [[40, 70], [80, 30], [120, 50], [160, 10]]);
    // Of powers of ten, and from above down.
    let powers = space(&format!("<c:lineChart>{}{IDS}</c:lineChart>{}", series(0, &["a", "b"], &["1", "100"], line), axes(UPRIGHT, "<c:logBase val=\"10\"/>", "")), "");
    assert_eq!((outlines(&powers), bare_words(&powers)[2..].to_vec()), (vec!["M60,90 L140,10 line=1,#010203".to_string()], vec!["1".to_string(), "10".into(), "100".into()]));
    let down = space(&format!("<c:lineChart>{}{IDS}</c:lineChart>{}", series(0, &["a", "b"], &["1", "4"], line), axes(UPRIGHT, "<c:orientation val=\"maxMin\"/><c:max val=\"4\"/><c:min val=\"0\"/>", "")), "");
    assert_eq!(outlines(&down), ["M60,30 L140,90 line=1,#010203"]);
}

/// Points and bubbles have two numbers; signs stand at them.
#[test]
fn points_have_two_numbers() {
    let both = |id: u8, at: &str| format!("<c:valAx><c:axId val=\"{id}\"/><c:scaling>{}</c:scaling><c:delete val=\"0\"/><c:axPos val=\"{at}\"/><c:majorTickMark val=\"none\"/>{BARE}<c:crossAx val=\"{}\"/><c:majorUnit val=\"2\"/></c:valAx>", scale(0.0, 4.0), 3 - id);
    let numbers = |name: &str, all: &[&str]| format!("<c:{name}><c:numRef><c:numCache>{}</c:numCache></c:numRef></c:{name}>", points(all));
    let of = |kind: &str, more: &str, inner: &str| space(&format!("<c:{kind}>{more}<c:ser><c:idx val=\"0\"/>{inner}{}{}</c:ser>{IDS}</c:{kind}>{}{}", numbers("xVal", &["1", "2", "4"]), numbers("yVal", &["1", "3", "2"]), both(1, "b"), both(2, "l")), "");
    let marked = "<c:marker><c:symbol val=\"square\"/><c:size val=\"4\"/><c:spPr><a:solidFill><a:srgbClr val=\"102030\"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr></c:marker>";
    let none = "<c:spPr><a:ln><a:noFill/></a:ln></c:spPr>";
    let alone = of("scatterChart", "<c:scatterStyle val=\"lineMarker\"/>", &format!("{none}{marked}"));
    assert_eq!(outlines(&alone), ["M58,68 L62,68 L62,72 L58,72 Z M98,28 L102,28 L102,32 L98,32 Z M178,48 L182,48 L182,52 L178,52 Z #102030"]);
    assert_eq!(bare_words(&alone), ["0", "2", "4", "0", "2", "4"]);
    // The area of a bubble is as its number: one that has four times as much is twice as wide.
    let bubbles = of("bubbleChart", "", "").replace("</c:yVal>", &format!("</c:yVal>{}", numbers("bubbleSize", &["1", "4", "1"])));
    let wide: Vec<f64> = figure(&bubbles).unwrap().parts.iter().map(|part| { let all: Vec<i32> = part.steps.iter().filter_map(|step| match step { Step::Move([x, _]) | Step::Line([x, _]) | Step::Curve([.., x, _]) => Some(*x), Step::Close => None }).collect(); f64::from(all.iter().max().unwrap() - all.iter().min().unwrap()) / f64::from(POINT) }).collect();
    assert!(wide.len() == 3 && (wide[1] / wide[0] - 2.0).abs() < 0.02 && (wide[2] - wide[0]).abs() < 0.01 && wide[1] > 10.0, "{wide:?}");
}

/// A slice is as large as its part of all; rings are in each other.
#[test]
fn pies_are_cut_by_their_numbers() {
    let of = |kind: &str, more: &str, all: &str| space(&format!("<c:{kind}><c:varyColors val=\"1\"/>{all}{more}</c:{kind}>"), "");
    let pie = figure(&of("pieChart", "", &series(0, &["a", "b"], &["1", "3"], ""))).unwrap();
    // From above to the right: 40 points around the middle of the plot.
    let ends = |part: &Part| { let mut all: Vec<[i32; 2]> = part.steps.iter().filter_map(|step| match step { Step::Move(at) | Step::Line(at) => Some(*at), Step::Curve([.., x, y]) => Some([*x, *y]), Step::Close => None }).collect(); let last = all.pop().unwrap(); [all[0], all[1], last].map(|[x, y]| format!("{},{}", point(x), point(y))) };
    assert_eq!(ends(&pie.parts[0]), ["100,50", "100,10", "140,50"]);
    assert_eq!(ends(&pie.parts[1]), ["100,50", "140,50", "100,10"]);
    assert_eq!(pie.parts.iter().map(|part| part.ground.unwrap().ink).collect::<Vec<_>>(), [[0x44, 0x72, 0xC4], [0xED, 0x7D, 0x31]]);
    let turned = figure(&of("pieChart", "<c:firstSliceAng val=\"90\"/>", &series(0, &["a", "b"], &["1", "3"], ""))).unwrap();
    assert_eq!(ends(&turned.parts[0]), ["100,50", "140,50", "100,90"]);
    // One that is out of it goes the way its middle is, and the pie is so much smaller; one that is all is a circle.
    let out = figure(&of("pieChart", "", &series(0, &["a", "b"], &["1", "1"], "<c:explosion val=\"0\"/><c:dPt><c:idx val=\"0\"/><c:explosion val=\"100\"/></c:dPt>"))).unwrap();
    assert_eq!(ends(&out.parts[0]), ["120,50", "120,30", "120,70"]);
    let all = figure(&of("pieChart", "", &series(0, &["a"], &["5"], ""))).unwrap();
    assert!(all.parts.len() == 1 && !all.parts[0].steps.iter().skip(1).any(|step| matches!(step, Step::Move(_))));
    // Two rings around a hole that is half of them.
    let rings = figure(&of("doughnutChart", "<c:holeSize val=\"50\"/>", &(series(0, &["a", "b"], &["1", "1"], "") + &series(1, &["a", "b"], &["1", "3"], "")))).unwrap();
    assert_eq!(rings.parts.iter().map(|part| match part.steps[0] { Step::Move([x, y]) => format!("{},{}", point(x), point(y)), _ => panic!("no beginning") }).collect::<Vec<_>>(), ["100,20", "100,80", "100,10", "140,50"]);
    // What is said of them stands in them if it has room there, and else beside them with a line to it if it is far.
    let tells = |more: &str, name: u8| format!("<c:dLbls>{more}<c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName val=\"{name}\"/><c:showSerName val=\"0\"/><c:showPercent val=\"1\"/><c:showBubbleSize val=\"0\"/><c:separator>: </c:separator><c:showLeaderLines val=\"1\"/></c:dLbls>");
    assert_eq!(words(&of("pieChart", "", &series(0, &["a", "b"], &["1", "1"], &tells("", 0)))), ["50%@126,50", "50%@74,50"]);
    let beside = words(&of("pieChart", "", &series(0, &["a long name", "b"], &["1", "1"], &tells("<c:dLblPos val=\"outEnd\"/>", 1))));
    let x = |one: &str| one.split(['@', ',']).nth(1).unwrap().parse::<i32>().unwrap();
    assert!(beside[0].starts_with("a long name: /50%@") && x(&beside[0]) > 140 && x(&beside[1]) < 70, "{beside:?}");
}

/// What a web says and how it is drawn.
#[test]
fn webs_go_around_their_middle() {
    let of = |style: &str| space(&format!("<c:radarChart><c:radarStyle val=\"{style}\"/>{}{IDS}</c:radarChart>{}", series(0, &["a", "b", "c", "d"], &["4", "2", "4", "0"], ""), axes(UPRIGHT, &scale(0.0, 4.0), "<c:majorUnit val=\"2\"/>")), "");
    let figure = figure(&of("filled")).unwrap();
    let steps = &figure.parts.iter().find(|part| part.ground.is_some()).unwrap().steps;
    let at: Vec<[f64; 2]> = steps.iter().filter_map(|step| match step { Step::Move(at) | Step::Line(at) => Some(at.map(|n| f64::from(n) / f64::from(POINT))), _ => None }).collect();
    let radius = 50.0 - at[0][1];
    assert!(at.len() == 4 && radius > 15.0 && (at[1][0] - 100.0 - radius / 2.0).abs() < 0.1 && (at[2][1] - 50.0 - radius).abs() < 0.1 && (at[3][0] - 100.0).abs() < 0.1, "{at:?}");
    assert_eq!(bare_words(&of("marker")), ["a", "b", "c", "d", "0", "2", "4"]);
}

/// From where to where an axis goes if the file does not say it, and by which steps.
#[test]
fn axes_go_as_far_as_their_numbers() {
    for (values, says) in [
        (&["1", "3"][..], "0 0.5 1 1.5 2 2.5 3 3.5"), (&["0.1", "0.93"], "0 0.2 0.4 0.6 0.8 1"), (&["100", "101", "102"], "99 99.5 100 100.5 101 101.5 102 102.5"), (&["-3", "5"], "-4 -2 0 2 4 6"), (&["-3", "-1"], "-3.5 -3 -2.5 -2 -1.5 -1 -0.5 0"), (&["0", "0"], "0 0.2 0.4 0.6 0.8 1 1.2"),
        (&["7"], "0 1 2 3 4 5 6 7 8"), (&["", ""], "0 0.2 0.4 0.6 0.8 1 1.2"), (&["12345", "99999"], "0 20000 40000 60000 80000 100000 120000"),
    ] {
        let names: Vec<&str> = ["a", "b", "c"][..values.len()].to_vec();
        // Small words, so that there is room for more steps.
        let chart = space(&format!("<c:lineChart>{}{IDS}</c:lineChart>{}", series(0, &names, values, ""), axes(UPRIGHT, "", "")), "").replace("</c:chartSpace>", "<c:txPr><a:bodyPr/><a:p><a:pPr><a:defRPr sz=\"400\"/></a:pPr></a:p></c:txPr></c:chartSpace>");
        let all = bare_words(&chart)[names.len()..].join(" ");
        assert_eq!(all, says, "{values:?}");
    }
}

/// Numbers as the formats of a workbook write them.
#[test]
fn numbers_are_written_by_their_format() {
    for (value, says) in [(0.0, "0"), (1.0, "1"), (-1.5, "-1.5"), (0.1 + 0.2, "0.3"), (1234567.25, "1234567.25"), (1.0 / 3.0, "0.3333333333"), (1e20, "1.00E20"), (-0.000_01, "-0.00001"), (100.0, "100")] { assert_eq!(plain(value), says); }
    for (value, format, says) in [
        (1234.5, "#,##0", "1,235"), (1234.5, "#,##0.00", "1,234.50"), (-1234.5, "#,##0.0;(#,##0.0)", "(1,234.5)"), (0.0, "0;-0;\"none\"", "none"), (0.256, "0%", "26%"), (0.256, "0.0%", "25.6%"), (5.0, "\"$\"0.00", "$5.00"),
        (5.0, "[$€-407] 0", "€ 5"), (5.5, "0.##", "5.5"), (5.0, "0.##", "5."), (12.0, "000", "012"), (1_500_000.0, "0.0,,\" m\"", "1.5 m"), (12345.0, "0.00E+00", "1.23E+04"), (7.0, "General", "7"), (7.0, "General\" kg\"", "7 kg"), (-0.2, "0", "0"), (0.5, "#", "1"),
        (37257.0, "m/d/yyyy", "1/1/2002"), (37257.0, "dd.mm.yy", "01.01.02"), (37257.0, "mmm yyyy", "Jan 2002"), (37257.0, "dddd, d mmmm", "Tuesday, 1 January"), (37257.75, "h:mm AM/PM", "6:00 PM"), (37257.75, "hh:mm:ss", "18:00:00"), (61.0, "d/m/yyyy", "1/3/1900"), (59.0, "d/m/yyyy", "28/2/1900"), (1.0, "d/m/yyyy", "1/1/1900"),
        (150.0, "[>100]\"much\";0", "much"), (50.0, "[>100]\"much\";0", "50"), (1.0, "", "1"), (1.0, "\"", ""), (3.0, "0\\ \\%", "3 %"),
    ] { assert_eq!(written(value, format), says, "{value} {format}"); }
    for seed in 0..random::rounds(3000) {
        let mut dice = random::Dice(seed);
        let format: String = (0..dice.roll(12)).map(|_| *dice.one(&["0", "#", "?", ".", ",", "%", "E+", "e-", "\"", "\\", "_", "*", "[", "]", "[>", "1", "$", ";", "m", "h", "s", "d", "yy", "AM/PM", "General", "@", "é", "-", " "])).collect();
        for value in [0.0, 1.0, -1.0, 1e300, -1e300, 1e-300, f64::MAX, 0.5, 123456.789, 2_958_466.0, 1e18] { assert!(written(value, &format).len() < 5000, "{value} {format}"); }
    }
}

/// The title, the legend, what is said of the numbers, the names of the axes and the table.
#[test]
fn charts_have_words() {
    let bars = |inner: &str, more: &str| format!("<c:barChart><c:barDir val=\"col\"/><c:varyColors val=\"0\"/>{}{more}{IDS}</c:barChart>{}", series(0, &["a", "b"], &["1", "3"], inner), axes(UPRIGHT, &scale(0.0, 4.0), "<c:majorUnit val=\"4\"/>"));
    let whole = |plot: &str, before: &str, after: &str| format!("<c:chartSpace {SPACES}><c:chart>{before}<c:plotArea>{plot}</c:plotArea>{after}</c:chart>{BARE}</c:chartSpace>");
    let firsts = |chart: &str| { let all = bare_words(chart); all[..all.len() - 4].to_vec() };
    let title = |words: &str| format!("<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:t>{words}</a:t></a:r></a:p></c:rich></c:tx></c:title>");
    assert_eq!(firsts(&whole(&bars("", ""), &title("Of its own"), "")), ["Of its own"]);
    // The name of the only series is the title, if the file has not put that away.
    assert_eq!(firsts(&whole(&bars("", ""), "<c:title/>", "")), ["First"]);
    assert_eq!(firsts(&whole(&bars("", ""), "<c:autoTitleDeleted val=\"0\"/>", "")), ["First"]);
    assert_eq!(firsts(&whole(&bars("", ""), "", "")), Vec::<String>::new());
    assert_eq!(firsts(&whole(&bars("", ""), "<c:title/><c:autoTitleDeleted val=\"1\"/>", "")), Vec::<String>::new());
    assert_eq!(firsts(&whole(&bars("", &series(1, &["a", "b"], &["1", "3"], "")), "<c:title/>", "")), ["Chart Title"]);
    // A long one has lines.
    let long = firsts(&whole(&bars("", ""), &title("This is a title of a chart that is so long that it has more lines than one"), ""));
    assert!(long[0].contains('/'), "{long:?}");
    // The legend names each series, or each number where these look different.
    let two = bars("", &series(1, &["a", "b"], &["2", "4"], ""));
    assert_eq!(bare_words(&whole(&two, "", "<c:legend><c:legendPos val=\"b\"/></c:legend>"))[..2], ["First", "Second"]);
    assert_eq!(bare_words(&whole(&two, "", "<c:legend><c:legendPos val=\"b\"/><c:legendEntry><c:idx val=\"0\"/><c:delete val=\"1\"/></c:legendEntry></c:legend>"))[..2], ["Second", "a"]);
    let pie = whole(&format!("<c:pieChart><c:varyColors val=\"1\"/>{}</c:pieChart>", series(0, &["a", "b"], &["1", "3"], "")), "", "<c:legend><c:legendPos val=\"r\"/></c:legend>");
    assert_eq!(bare_words(&pie), ["a", "b"]);
    let place = |words: &[String], name: &str| -> [i32; 2] { let one = words.iter().find(|one| one.starts_with(&format!("{name}@"))).unwrap_or_else(|| panic!("no {name} in {words:?}")); let mut all = one.split(['@', ',']).skip(1).map(|n| n.parse().unwrap()); [all.next().unwrap(), all.next().unwrap()] };
    for (side, right) in [("r", true), ("l", false)] { let all = words(&whole(&two, "", &format!("<c:legend><c:legendPos val=\"{side}\"/></c:legend>"))); assert_eq!(place(&all, "First")[0] > place(&all, "b")[0], right, "{side} {all:?}"); }
    // What is said of each number: above its bar, in the middle of it, of its own, or nothing.
    let says = |inner: &str| format!("<c:dLbls>{inner}<c:showLegendKey val=\"0\"/><c:showVal val=\"1\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/></c:dLbls>");
    let of = |inner: &str| { let all = words(&space(&bars(&says(inner), ""), "")); all[4..].to_vec() };
    assert_eq!(of("<c:numFmt formatCode=\"0.0\" sourceLinked=\"0\"/>"), ["1.0@60,62", "3.0@140,22"]);
    assert_eq!(of("<c:dLblPos val=\"ctr\"/>"), ["1@60,80", "3@140,60"]);
    assert_eq!(of("<c:dLbl><c:idx val=\"0\"/><c:delete val=\"1\"/></c:dLbl>"), ["3@140,22"]);
    let field = "<c:dLbl><c:idx val=\"0\"/><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:t>it is </a:t></a:r><a:fld type=\"VALUE\"><a:t>[VALUE]</a:t></a:fld><a:r><a:t> of </a:t></a:r><a:fld type=\"CATEGORYNAME\"><a:t>[NAME]</a:t></a:fld></a:p></c:rich></c:tx><c:showVal val=\"1\"/></c:dLbl>";
    assert_eq!(of(field)[0].split('@').next().unwrap(), "it is 1 of /a");
    // Axes have titles; that of an upright one is turned.
    let titled = bars("", "").replacen("<c:majorTickMark", &format!("{}<c:majorTickMark", title("Across")), 1);
    let at = titled.rfind("<c:majorTickMark").unwrap();
    let titled = words(&whole(&[&titled[..at], &title("Up"), &titled[at..]].concat(), "", ""));
    assert!(titled.iter().any(|one| one.starts_with("Up@") && one.ends_with("@2700")) && place(&titled, "Across")[1] > place(&titled, "a")[1], "{titled:?}");
    // The table has the numbers, and the names that the axis had.
    let table = bare_words(&whole(&(two.clone() + "<c:dTable><c:showHorzBorder val=\"1\"/><c:showVertBorder val=\"1\"/><c:showOutline val=\"1\"/><c:showKeys val=\"1\"/></c:dTable>"), "", ""));
    for name in ["a", "b", "First", "Second", "1", "2", "3"] { assert_eq!(table.iter().filter(|one| *one == name).count(), 1, "{name} in {table:?}"); }
    // Black that the file says is black on any ground.
    let black = whole(&bars("", ""), &title("Black").replace("<a:r>", "<a:r><a:rPr><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:rPr>"), "");
    assert!(holds(&figure(&black).unwrap())[0].contains("Black"));
}

/// Shapes that were drawn over a chart, by their place in it; what is missing or not drawn here is told.
#[test]
fn what_is_over_a_chart_is_drawn() {
    let plot = format!("<c:barChart><c:barDir val=\"col\"/><c:gapWidth val=\"100\"/>{}{IDS}</c:barChart>{}", series(0, &["a"], &["4"], ""), axes(UPRIGHT, &scale(0.0, 4.0), ""));
    let chart = space(&plot, "").replace("</c:chartSpace>", "<c:userShapes r:id=\"rIdS\"/></c:chartSpace>");
    let anchor = |kind: &str, inner: &str| format!("<cdr:{kind}><cdr:from><cdr:x>0.25</cdr:x><cdr:y>0.5</cdr:y></cdr:from>{inner}</cdr:{kind}>");
    let drawn = |name: &str, more: &str| format!("<cdr:sp>{}{more}</cdr:sp>", shape(&placed(7, 7, 7, 7, ""), &form(name), &solid("0A0B0C")).replace("wps:", "cdr:").replace("<cdr:wsp>", "").replace("</cdr:wsp>", "").replace("<cdr:bodyPr/>", ""));
    let to = "<cdr:to><cdr:x>0.75</cdr:x><cdr:y>1</cdr:y></cdr:to>";
    let of = |shapes: &str| {
        let shapes = format!("<c:userShapes {SPACES} xmlns:cdr=\"http://schemas.openxmlformats.org/drawingml/2006/chartDrawing\">{shapes}</c:userShapes>");
        let leads = format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rIdS\" Type=\"{KIND}/chartUserShapes\" Target=\"../drawings/drawing1.xml\"/></Relationships>");
        figures(&opened(&holding_it(&chart, &[("word/charts/_rels/chart1.xml.rels", &leads), ("word/drawings/drawing1.xml", &shapes)])).unwrap()).pop().unwrap()
    };
    let parts = |figure: &Figure| said(figure).split(" | ").skip(1).map(String::from).collect::<Vec<_>>();
    let bar = "M60,10 L140,10 L140,90 L60,90 Z #4472c4";
    assert_eq!(parts(&of(&anchor("relSizeAnchor", &(to.to_string() + &drawn("rect", ""))))), [bar, "M50,50 L150,50 L150,100 L50,100 Z #0a0b0c"]);
    assert_eq!(parts(&of(&anchor("absSizeAnchor", &("<cdr:ext cx=\"127000\" cy=\"254000\"/>".to_string() + &drawn("rect", ""))))), [bar, "M50,50 L60,50 L60,70 L50,70 Z #0a0b0c"]);
    // Words in one; and one that lies on its side, whose place is that of how it then is.
    let wordy = of(&anchor("relSizeAnchor", &(to.to_string() + &drawn("rect", "<cdr:txBody><a:bodyPr anchor=\"ctr\"/><a:p><a:r><a:rPr sz=\"1400\" b=\"1\"/><a:t>over it</a:t></a:r></a:p></cdr:txBody>"))));
    assert!(wordy.whole && holds(&wordy).iter().any(|one| one.contains("over it")), "{:?}", holds(&wordy));
    let turned = of(&anchor("relSizeAnchor", &(to.to_string() + &drawn("rect", "").replace("<a:xfrm>", "<a:xfrm rot=\"5400000\">"))));
    let corners = |part: &Part| { let all: Vec<[i32; 2]> = part.steps.iter().filter_map(|step| match step { Step::Move(at) | Step::Line(at) => Some(*at), _ => None }).collect(); [0, 1].map(|side| (all.iter().map(|at| at[side]).min().unwrap() / POINT, all.iter().map(|at| at[side]).max().unwrap() / POINT)) };
    assert_eq!(corners(turned.parts.last().unwrap()), [(50, 150), (50, 100)]);
    // The part with them is not there.
    assert!(!figures(&opened(&holding_it(&chart, &[])).unwrap()).pop().unwrap().whole);
    // The chart is not there, or is of a kind that is not drawn: its frame is then all there is.
    assert!(figures(&opened(&holding(&body(&sized(&format!("<c:chart {SPACES} r:id=\"rIdC\"/>"), 2_540_000, 1_270_000)))).unwrap()).is_empty());
    let surface = figure(&format!("<c:chartSpace {SPACES}><c:chart><c:plotArea><c:surfaceChart>{}{IDS}</c:surfaceChart>{}</c:plotArea></c:chart></c:chartSpace>", series(0, &["a"], &["4"], ""), axes(UPRIGHT, "", ""))).unwrap();
    assert!(!surface.whole && surface.parts.len() == 1, "{}", said(&surface));
    assert!(figure(&space(&plot, "")).unwrap().whole);
    assert!(!figure(&space(&plot.replace("</c:ser>", "<c:trendline/></c:ser>"), "")).unwrap().whole);
}

/// A chart is told of no longer once it is drawn, and its file is left as it was.
#[test]
fn a_drawn_chart_is_kept_as_it_is() {
    let chart = space(&format!("<c:barChart><c:barDir val=\"col\"/>{}{IDS}</c:barChart>{}", series(0, &["a"], &["4"], ""), axes(UPRIGHT, "", "")), "");
    let bytes = holding_it(&chart, &[]);
    let document = opened(&bytes).unwrap();
    let (again, _) = crate::packed::unpack(&crate::packed::pack(&document, Place::default())).unwrap();
    assert_eq!(figures(&again), figures(&document));
    let written = made(&document).bytes;
    assert_eq!(part(&written, "word/charts/chart1.xml"), chart);
    assert_eq!(part(&written, "word/document.xml"), part(&bytes, "word/document.xml"));
}

/// Files that are not as they should be: numbers of any size, too many of them, elements that are missing.
#[test]
fn hostile_charts_have_bounds() {
    let names: Vec<String> = (0..6000).map(|nth| format!("{}", nth % 97)).collect();
    let many: Vec<&str> = names.iter().map(String::as_str).collect();
    let says = "<c:dLbls><c:showVal val=\"1\"/><c:showCatName val=\"1\"/><c:dLblPos val=\"outEnd\"/></c:dLbls>";
    for kind in ["<c:barChart><c:barDir val=\"bar\"/>", "<c:lineChart><c:marker val=\"1\"/>", "<c:areaChart>", "<c:pieChart>", "<c:doughnutChart>", "<c:radarChart>"] {
        let end = kind[..kind.find('>').unwrap() + 1].replace('<', "</");
        let figure = figure(&space(&format!("{kind}{}{IDS}{end}{}", series(0, &many, &many, says), axes(UPRIGHT, "", "")), "<c:legend/>"));
        let figure = figure.unwrap();
        assert!(figure.parts.len() <= 4001 && figure.inner.len() <= 4001, "{kind} {} {}", figure.parts.len(), figure.inner.len());
    }
    let numbers = ["1", "-3", "2.5", "", "4", "1e300", "-1e308", "1e-320", "0", "NaN", "inf", "38000", "37000.5"];
    let sorts = ["barChart", "bar3DChart", "lineChart", "areaChart", "pieChart", "doughnutChart", "radarChart", "scatterChart", "bubbleChart", "stockChart"];
    for seed in 0..random::rounds(1500) {
        let mut dice = random::Dice(seed);
        let mut plot = String::new();
        for _ in 0..1 + dice.roll(2) {
            let sort = *dice.one(&sorts);
            let count = dice.roll(6);
            let mut all = String::new();
            for nth in 0..dice.roll(4) {
                let values: Vec<&str> = (0..count).map(|_| *dice.one(&numbers)).collect();
                let more = format!("<c:explosion val=\"{}\"/>{}<c:dLbls>{}<c:dLblPos val=\"{}\"/><c:showVal val=\"{}\"/><c:showPercent val=\"1\"/></c:dLbls><c:marker><c:symbol val=\"{}\"/></c:marker><c:smooth val=\"{}\"/>", dice.one(&numbers), ["", "<c:dPt><c:idx val=\"1\"/><c:spPr><a:noFill/></c:spPr></c:dPt>"][dice.roll(2)], ["", "<c:dLbl><c:idx val=\"0\"/><c:layout><c:manualLayout><c:x val=\"0.3\"/><c:y val=\"-9\"/></c:manualLayout></c:layout><c:txPr><a:bodyPr rot=\"-2700000\"/></c:txPr></c:dLbl>"][dice.roll(2)], dice.one(&["ctr", "inEnd", "inBase", "outEnd", "bestFit", "l", "r", "t", "b"]), dice.roll(2), dice.one(&["none", "x", "star", "circle", "auto"]), dice.roll(2));
                let mut one = series(nth, &["a", "a name of more words", "c", "d", "e", "f"][..count], &values, &more);
                if sort == "scatterChart" || sort == "bubbleChart" { one = one.replace("c:cat>", "c:xVal>").replace("c:val>", "c:yVal>"); }
                if dice.roll(3) == 0 { one = one.replace("strRef", "numRef").replace("strCache", "numCache"); }
                all.push_str(&one);
            }
            plot.push_str(&format!("<c:{sort}><c:barDir val=\"{}\"/><c:grouping val=\"{}\"/><c:gapWidth val=\"{}\"/><c:overlap val=\"{}\"/><c:varyColors val=\"{}\"/>{all}<c:holeSize val=\"{}\"/>{}{}{IDS}</c:{sort}>", dice.one(&["bar", "col"]), dice.one(&["clustered", "stacked", "percentStacked"]), dice.one(&numbers), dice.one(&numbers), dice.roll(2), dice.one(&numbers), ["", "<c:hiLowLines/>"][dice.roll(2)], ["", "<c:upDownBars/>"][dice.roll(2)]));
        }
        let mut ends = String::new();
        for name in ["max", "min", "logBase"] { if dice.roll(3) == 0 { ends.push_str(&format!("<c:{name} val=\"{}\"/>", dice.one(&numbers))); } }
        if dice.roll(4) == 0 { ends.push_str("<c:orientation val=\"maxMin\"/>"); }
        let more = format!("<c:majorUnit val=\"{}\"/><c:crosses val=\"{}\"/><c:majorGridlines/><c:minorGridlines/><c:title/>", dice.one(&numbers), dice.one(&["min", "max", "autoZero"]));
        plot.push_str(&axes([["b", "l"], ["l", "b"]][dice.roll(2)], &ends, &more).replace("catAx", dice.one(&["catAx", "catAx", "dateAx", "valAx"])).replace("nextTo", dice.one(&["nextTo", "low", "high", "none"])));
        if dice.roll(4) == 0 { plot.push_str("<c:dTable/>"); }
        let mut chart = space(&plot, &format!("<c:legend><c:legendPos val=\"{}\"/></c:legend>", dice.one(&["l", "r", "t", "b", "tr"])));
        if dice.roll(2) == 0 { chart = chart.replace(INNER, ""); }
        if dice.roll(2) == 0 { chart = chart.replace("<c:autoTitleDeleted val=\"1\"/>", "<c:title/>"); }
        // Some of its elements are taken away or say something else.
        for _ in 0..dice.roll(4) {
            let all: Vec<usize> = chart.match_indices(" val=\"").map(|(at, _)| at + 6).collect();
            if all.is_empty() { break; }
            let at = all[dice.roll(all.len())];
            let end = at + chart[at..].find('"').unwrap();
            chart.replace_range(at..end, dice.one(&["0", "-1", "99999999999", "1e308", "NaN", "", "x", "-0.00001", "50%"]));
        }
        let Some(figure) = figure(&chart) else { continue };
        for step in figure.parts.iter().flat_map(|part| &part.steps) { let all: &[i32] = match step { Step::Move(p) => p, Step::Line(p) => p, Step::Curve(p) => p, Step::Close => &[] }; assert!(all.iter().all(|n| (-FAR..=FAR).contains(n)), "seed {seed}"); }
        for one in &figure.inner { if let Inside::Words(words) = &one.what { assert!(words.place.iter().all(|n| (-2 * FAR..=2 * FAR).contains(n)), "seed {seed} {:?}", words.place); } }
    }
}
