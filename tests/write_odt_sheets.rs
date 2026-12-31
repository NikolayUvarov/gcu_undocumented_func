//! Sheets of several sizes in `.odt` files (000-APP-0384): the kinds of pages that a text asks for, those that are made for its parts, and
//! what becomes of them when the parts change.
use super::*;
use crate::paper::Paper;
use crate::sheets::papers;

fn side() -> Paper { Paper { wide: 2970, high: 2100, ..Paper::default() } }
fn small() -> Paper { Paper { wide: 1480, high: 2100, ..Paper::default() } }
fn sizes(document: &Document) -> String { papers(document).into_iter().map(|(nth, paper)| format!("{nth}:{}", paper.size("x"))).collect::<Vec<_>>().join(" ") }
fn of(text: &str) -> Document { files::read(text.as_bytes()).unwrap().0 }
/// Written and read again: the same papers, and what the file says of its text and of its pages.
fn round(document: &Document) -> (Document, String, String) {
    let written = odt::write(document, None, NONE, NOWHERE).unwrap();
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?}", written.left);
    let bytes = written.bytes;
    let again = opened(&bytes).unwrap();
    assert_eq!(sizes(&again), sizes(document));
    (again, part(&bytes, "content.xml"), part(&bytes, "styles.xml"))
}
/// The kinds of pages that a file has, and those that the styles of its text ask for.
fn kinds(content: &str, styles: &str) -> [Vec<String>; 2] {
    let after = |text: &str, tag: &str| { let mut all: Vec<_> = text.split(tag).skip(1).map(|rest| rest.split('"').next().unwrap().to_string()).filter(|name| !name.is_empty()).collect(); all.sort(); all.dedup(); all };
    [after(styles, "<style:master-page style:name=\""), after(content, "style:master-page-name=\"")]
}

#[test]
fn parts_become_kinds_of_pages() {
    let document = of("---\nwrite: 2\n---\n\none\n\n{paper=A4-landscape margins=20,20,20,25}\ntwo\n\n{paper=A4 margins=20,20,20,25}\n| a |\n| --- |\n\n{paper=A4-landscape margins=20,20,20,25}\nthree\n\n{page-break}\nfour\n");
    let (mut again, content, styles) = round(&document);
    // Two parts on the same paper are of one kind; the first is of the kind that any text is of.
    assert_eq!(kinds(&content, &styles), [["Standard", "Wmp1"], ["Standard", "Wmp1"]], "{content}\n{styles}");
    // One part on another paper gets a kind of its own, and the other keeps the one it had.
    let three = again.paragraphs.iter().position(|p| p.text() == "three").unwrap();
    (again.paragraphs[three].page, again.paragraphs[three].origin) = (small().into(), None);
    let (mut again, content, styles) = round(&again);
    assert_eq!(kinds(&content, &styles), [["Standard", "Wmp1", "Wmp2"]; 2]);
    // Without parts all is on the first kind. A kind stays as long as a style in the file asks for it, used or not.
    for paragraph in &mut again.paragraphs { if paragraph.page.sheet().is_some() { (paragraph.page, paragraph.origin) = (true.into(), None); } }
    let (again, content, styles) = round(&again);
    let [there, asked] = kinds(&content, &styles);
    assert!(sizes(&again) == "0:210x297" && asked.iter().all(|name| there.contains(name)), "{there:?} {asked:?}");
}

/// The first page of a file is of the kind that its first paragraph asks for. Without that paragraph the text is on it all the same.
#[test]
fn a_first_part_keeps_its_kind() {
    let first = of("---\nwrite: 2\n---\n\n{paper=A4-landscape margins=20,20,20,25}\none\n\ntwo\n\n{paper=A5 margins=20,20,20,25}\nthree\n");
    assert_eq!((sizes(&first).as_str(), crate::sheets::first(&first)), ("0:297x210 2:148x210", side()));
    let (again, ..) = round(&first);
    let paragraph = |style: &str, words: &str| format!("<text:p text:style-name=\"{style}\">{words}</text:p>");
    let bytes = kept(&again).unwrap();
    let wide = "<style:page-layout style:name=\"Lay2\"><style:page-layout-properties fo:page-width=\"297mm\" fo:page-height=\"210mm\" style:print-orientation=\"landscape\" fo:margin-top=\"20mm\" fo:margin-right=\"20mm\" fo:margin-bottom=\"20mm\" fo:margin-left=\"25mm\"/></style:page-layout></office:automatic-styles>";
    let styles = part(&holding(""), "styles.xml");
    let styles = styles.replacen("</office:automatic-styles>", wide, 1).replacen("</office:master-styles>", "<style:master-page style:name=\"Wide\" style:page-layout-name=\"Lay2\"/></office:master-styles>", 1);
    assert!(styles.contains("\"Wide\"") && styles.contains("\"Lay2\""), "{styles}");
    let body = paragraph("P1", "one") + &paragraph("", "two") + &paragraph("P2", "three");
    let own = |name: &str, master: &str| format!("<style:style style:name=\"{name}\" style:family=\"paragraph\" style:master-page-name=\"{master}\"/>");
    let content = part(&holding(&body.replace(" text:style-name=\"\"", "")), "content.xml").replace("<office:automatic-styles/>", "<office:automatic-styles></office:automatic-styles>").replacen("<office:automatic-styles>", &(String::from("<office:automatic-styles>") + &own("P1", "Wide") + &own("P2", "Standard")), 1);
    let document = opened(&with(&bytes, &[("styles.xml", &styles), ("content.xml", &content)])).unwrap();
    assert_eq!((sizes(&document).as_str(), document.paper), ("0:297x210 2:210x297", side()));
    // Left as it is it stays so; and the kind goes on with the paragraph that is the first now.
    assert_eq!(part(&kept(&document).unwrap(), "content.xml"), content);
    let mut other = document.clone();
    other.paragraphs.remove(0);
    let (_, now, all) = round(&other);
    assert_eq!(kinds(&now, &all), [["Standard", "Wide"]; 2], "{now}");
}

/// The same picture on two papers takes the same part of the text on neither: each keeps how wide it is.
#[test]
fn a_picture_on_two_papers() {
    let frame = "<text:p>a<draw:frame draw:name=\"one\" text:anchor-type=\"as-char\" svg:width=\"80mm\" svg:height=\"40mm\"><draw:image xlink:href=\"Pictures/a.png\"/></draw:frame></text:p>";
    let empty = holding(&(String::from(frame) + "<text:p>b</text:p>" + frame));
    let mut document = opened(&empty).unwrap();
    document.paragraphs[2].page = side().into();
    document.paragraphs[2].origin = None;
    let bytes = kept(&document).unwrap();
    let read = opened(&bytes).unwrap();
    let widths = |document: &Document| document.paragraphs.iter().flat_map(|p| p.rich.runs.iter()).filter_map(|run| match document.get(run.look.object) { Some(Thing::Image { width, .. }) => Some(*width), _ => None }).collect::<Vec<_>>();
    assert_eq!((sizes(&read).as_str(), widths(&read).len()), ("0:210x297 2:297x210", 2));
    // Words beside them change nothing of either.
    let mut other = read.clone();
    for nth in [0, 2] { let end = other.paragraphs[nth].text().len(); other.paragraphs[nth].rich.replace(end..end, &Rich::plain(" more")); other.paragraphs[nth].origin = None; }
    let content = part(&kept(&other).unwrap(), "content.xml");
    let (was, now) = (part(&bytes, "content.xml"), content);
    let drawn = |text: &str| text.match_indices("svg:width=\"").map(|(at, tag)| text[at + tag.len()..].split('"').next().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!((drawn(&was).len(), drawn(&was)), (2, drawn(&now)));
    assert_eq!(widths(&opened(&kept(&other).unwrap()).unwrap()), widths(&read));
}
