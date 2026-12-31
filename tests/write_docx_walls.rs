//! How the cells of a table look in `.docx` files (000-APP-0378): read from the cells, the table and its style, and written; and the
//! lines and grounds of paragraphs (000-APP-0380).
use super::*;
use crate::attributes;
use crate::walls::Walls;

/// The looks of all cells in words, a cell of several paragraphs once.
fn looks(document: &Document) -> Vec<String> {
    walls::cells(&document.paragraphs, 0..document.paragraphs.len(), 0).into_iter().map(|(cell, _)| { let mut words = Vec::new(); walls::Told::between(&Walls::default(), &document.walls(cell.walls)).words(&mut words); words.join(" ") }).collect()
}
const LINE: &str = "w:val=\"single\" w:sz=\"8\" w:space=\"0\" w:color=\"000000\"";
/// A table: what is said of it, and its rows, each with what is said of it and its cells: what is said, and the words.
fn table(own: &str, rows: &[(&str, &[(&str, &str)])]) -> String {
    let columns = rows.iter().map(|(_, cells)| cells.len()).max().unwrap();
    let rows: String = rows.iter().map(|(own, cells)| {
        let cells: String = cells.iter().map(|(own, words)| format!("<w:tc><w:tcPr><w:tcW w:w=\"1500\" w:type=\"dxa\"/>{own}</w:tcPr><w:p><w:r><w:t>{words}</w:t></w:r></w:p></w:tc>")).collect();
        format!("<w:tr>{own}{cells}</w:tr>")
    }).collect();
    format!("<w:tbl><w:tblPr>{own}</w:tblPr><w:tblGrid>{}</w:tblGrid>{rows}</w:tbl><w:p/>", "<w:gridCol w:w=\"1500\"/>".repeat(columns))
}
/// A file with these styles of tables beside its own, and this text.
fn styled(styles: &str, body: &str) -> Vec<u8> {
    let bytes = holding(body);
    let sheet = part(&bytes, "word/styles.xml").replace("</w:styles>", &format!("{styles}</w:styles>"));
    with(&bytes, &[("word/styles.xml", &sheet)])
}
fn read(styles: &str, body: &str) -> Document { opened(&styled(styles, body)).unwrap() }
/// Something else is said of the cell with this text, and the table is no longer the file's own.
fn says(document: &mut Document, words: &str, all: &str) {
    let at = document.paragraphs.iter().position(|p| p.text() == words).unwrap();
    let id = walls::Known::default().id(document, attributes::walls(all));
    let Some(Frame::Cell(cell)) = document.paragraphs[at].within.last_mut() else { panic!() };
    cell.walls = id;
    for paragraph in &mut document.paragraphs { paragraph.origin = None; }
}

#[test]
fn a_table_and_its_cells_say_how_they_look() {
    // Nothing is said: Word shows no lines, and has 1.9 mm beside the words.
    assert_eq!(looks(&read("", &table("", &[("", &[("", "a"), ("", "b")])]))), ["lines=none room=0,1.9,0,1.9mm"; 2]);
    // Lines around the table and within it, more room, and a cell that says what it has otherwise.
    let borders = format!("<w:tblBorders><w:top {LINE}/><w:left w:val=\"double\" w:sz=\"4\" w:color=\"C00000\"/><w:bottom {LINE}/><w:right w:val=\"nil\"/><w:insideH w:val=\"dotted\" w:sz=\"4\" w:color=\"auto\"/></w:tblBorders><w:tblCellMar><w:top w:w=\"57\" w:type=\"dxa\"/><w:left w:w=\"0\" w:type=\"dxa\"/></w:tblCellMar>");
    let own = "<w:tcBorders><w:bottom w:val=\"dashSmallGap\" w:sz=\"12\" w:color=\"0000FF\"/></w:tcBorders><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"FFF2CC\"/><w:tcMar><w:right w:w=\"567\" w:type=\"dxa\"/></w:tcMar><w:vAlign w:val=\"center\"/>";
    let document = read("", &table(&borders, &[("<w:trPr><w:trHeight w:val=\"567\"/></w:trPr>", &[(own, "a"), ("", "b")]), ("<w:trPr><w:trHeight w:val=\"1134\" w:hRule=\"exact\"/></w:trPr>", &[("", "c"), ("", "d")])]));
    assert_eq!(looks(&document), [
        "line-above=1pt,#000000 line-right=none line-below=1.5pt,dashed,#0000ff line-left=0.5pt,double,#c00000 background=#fff2cc stands=middle height=10mm room=1,10,0,0mm",
        "line-above=1pt,#000000 line-right=none line-below=0.5pt,dotted,#000000 line-left=none height=10mm room=1,1.9,0,0mm",
        "line-above=1.5pt,dashed,#0000ff line-right=none line-below=1pt,#000000 line-left=0.5pt,double,#c00000 height=exactly-20mm room=1,1.9,0,0mm",
        "line-above=0.5pt,dotted,#000000 line-right=none line-below=1pt,#000000 line-left=none height=exactly-20mm room=1,1.9,0,0mm",
    ]);
}

#[test]
fn a_tables_style_is_read_with_its_parts() {
    let whole = format!("<w:tblPr><w:tblStyleRowBandSize w:val=\"1\"/><w:tblBorders><w:top {LINE}/><w:bottom {LINE}/></w:tblBorders></w:tblPr>");
    let part = |name: &str, fill: &str| format!("<w:tblStylePr w:type=\"{name}\"><w:tcPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{fill}\"/></w:tcPr></w:tblStylePr>");
    let styles = format!("<w:style w:type=\"table\" w:styleId=\"Base\"><w:name w:val=\"Base\"/>{whole}</w:style><w:style w:type=\"table\" w:styleId=\"Bands\"><w:name w:val=\"Bands\"/><w:basedOn w:val=\"Base\"/>{}{}{}{}</w:style>", part("firstRow", "111111"), part("firstCol", "222222"), part("band1Horz", "333333"), part("nwCell", "444444"));
    let grounds = |look: &str, head: &str| {
        let rows: Vec<(String, [(&str, &str); 2])> = (0..5).map(|row| (if row < 2 { head.to_string() } else { String::new() }, [("", "a"), ("", "b")])).collect();
        let rows: Vec<(&str, &[(&str, &str)])> = rows.iter().map(|(own, cells)| (own.as_str(), &cells[..])).collect();
        let document = read(&styles, &table(&format!("<w:tblStyle w:val=\"Bands\"/><w:tblLook {look}/>"), &rows));
        assert!(looks(&document)[0].contains("line-above=1pt,#000000") && looks(&document)[9].contains("line-below=1pt,#000000"));
        walls::cells(&document.paragraphs, 0..document.paragraphs.len(), 0).iter().map(|(cell, _)| match document.walls(cell.walls).ground { walls::Ground::Ink([own, ..]) => char::from(b'0' + own / 0x11), _ => '-' }).collect::<String>()
    };
    // The first row, the first column, their corner, and every second row of the others.
    assert_eq!(grounds("w:val=\"04A0\"", ""), "41232-232-");
    assert_eq!(grounds("w:firstRow=\"0\" w:firstColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"", ""), "33--33--33");
    assert_eq!(grounds("w:firstRow=\"1\" w:firstColumn=\"0\" w:noHBand=\"1\" w:noVBand=\"1\"", ""), "11--------");
    // All rows of a head that comes again on each page are its first one, and the bands begin after them.
    assert_eq!(grounds("w:firstRow=\"1\" w:firstColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"", "<w:trPr><w:tblHeader/></w:trPr>"), "111133--33");
}

#[test]
fn what_is_said_otherwise_is_written_and_the_rest_stays() {
    let borders = format!("<w:tblBorders><w:top {LINE}/><w:left {LINE}/><w:bottom {LINE}/><w:right {LINE}/><w:insideH {LINE}/><w:insideV {LINE}/></w:tblBorders>");
    let own = "<w:tcBorders><w:top w:val=\"triple\" w:sz=\"6\" w:space=\"0\" w:color=\"C00000\"/></w:tcBorders><w:noWrap/>";
    let bytes = styled("", &table(&borders, &[("<w:trPr><w:cantSplit/></w:trPr>", &[(own, "a"), ("", "b")]), ("", &[("", "c"), ("", "d")])]));
    let mut document = opened(&bytes).unwrap();
    says(&mut document, "a", "line-above=0.75pt,double,#c00000 line-right=1pt,#000000 line-below=2pt,double,#00ff00 line-left=1pt,#000000 background=#102030 stands=bottom height=exactly-10mm room=0,1.9,0,1.9mm");
    says(&mut document, "b", "lines=1pt,#000000 height=exactly-10mm room=0,1.9,0,1.9mm");
    says(&mut document, "c", "lines=1pt,#000000 line-above=2pt,double,#00ff00 room=0,1.9,0,1.9mm");
    let want = looks(&document);
    let written = made(&document);
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?} {:?}", written.lost, written.left);
    assert_eq!(looks(&opened(&written.bytes).unwrap()), want);
    let text = part(&written.bytes, "word/document.xml");
    for there in ["<w:top w:val=\"triple\" w:sz=\"6\" w:space=\"0\" w:color=\"C00000\"/><w:bottom w:val=\"double\" w:sz=\"16\" w:space=\"0\" w:color=\"00FF00\"/></w:tcBorders><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"102030\"/><w:noWrap/><w:vAlign w:val=\"bottom\"/>", "<w:cantSplit/><w:trHeight w:val=\"567\" w:hRule=\"exact\"/>", &borders] { assert!(text.contains(there), "{there}\n{text}"); }
}

#[test]
fn a_table_of_ours_says_what_most_cells_have() {
    let text = "---\nwrite: 2\n---\n\n::: table lines=1pt,#000000 room=0.5,2,0.5,2mm\n::: row head\n::: cell height=12mm background=#1f4e79\na\n::: cell\nb\n::: row\n::: cell\nc\n::: cell lines=none stands=middle\nd\n:::\n";
    let document = blocks::read(text).unwrap();
    let written = made(&document);
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?} {:?}", written.lost, written.left);
    let there = opened(&written.bytes).unwrap();
    assert_eq!(looks(&there), looks(&document));
    let text = part(&written.bytes, "word/document.xml");
    let own = &text[text.find("<w:tblPr>").unwrap()..text.find("</w:tblPr>").unwrap()];
    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] { assert!(own.contains(&format!("<w:{side} {LINE}/>")), "{own}"); }
    // Only two cells differ from it, and one row.
    assert_eq!((text.matches("<w:tcBorders>").count(), text.matches("<w:trHeight ").count(), text.matches("<w:vAlign ").count()), (1, 1, 1));
}

// --- Paragraphs ---

/// The lines and grounds of all paragraphs in words.
fn boxes(document: &Document) -> Vec<String> { document.paragraphs.iter().map(|p| { let mut words = Vec::new(); document.said_box(p).words(&mut words); words.join(" ") }).collect() }
fn paragraph(own: &str, words: &str) -> String { format!("<w:p><w:pPr>{own}</w:pPr><w:r><w:t>{words}</w:t></w:r></w:p>") }
/// Other lines and another ground are said of a paragraph, and it is no longer the file's own.
fn boxed(document: &mut Document, nth: usize, all: &str) {
    let id = walls::Known::default().boxed(document, attributes::read(&format!("{{{all}}}")).unwrap().0.walls.on(&walls::PLAIN));
    (document.paragraphs[nth].walls, document.paragraphs[nth].origin) = (id, None);
}
const AROUND: &str = "<w:pBdr><w:top w:val=\"single\" w:sz=\"8\" w:space=\"1\" w:color=\"000000\"/><w:left w:val=\"single\" w:sz=\"8\" w:space=\"4\" w:color=\"000000\"/><w:bottom w:val=\"single\" w:sz=\"8\" w:space=\"1\" w:color=\"000000\"/><w:right w:val=\"single\" w:sz=\"8\" w:space=\"4\" w:color=\"000000\"/></w:pBdr>";

#[test]
fn a_paragraph_says_its_lines_and_its_ground() {
    let body = [
        paragraph(AROUND, "a"),
        paragraph("<w:pBdr><w:top w:val=\"nil\"/><w:bottom w:val=\"double\" w:sz=\"6\" w:space=\"10\" w:color=\"auto\"/><w:between w:val=\"single\" w:sz=\"4\" w:space=\"1\" w:color=\"auto\"/></w:pBdr>", "b"),
        paragraph("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"FFF2CC\"/>", "c"), paragraph("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"auto\"/>", "d"),
        // What Word makes of `---` is a rule; a line with a colour of its own is one of an empty paragraph.
        "<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"auto\"/></w:pBdr></w:pPr></w:p>".into(), "<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"C00000\"/></w:pBdr></w:pPr></w:p>".into(),
    ].concat();
    let document = opened(&holding(&body)).unwrap();
    assert_eq!(boxes(&document), ["lines=1pt,#000000", "line-below=0.75pt,double,#000000 room=0.4,1.4,3.5,1.4mm", "background=#fff2cc", "", "", "line-below=0.75pt,#c00000"]);
    assert_eq!((document.paragraphs[4].kind, document.paragraphs[5].kind), (Kind::Rule, Kind::Body));
    // Only the line between two is one that is not shown.
    assert_eq!(document.source.beside, [("paragraphs with looks that are not shown".to_string(), 1)]);
}

#[test]
fn its_style_and_those_behind_it_say_the_rest() {
    let style = |name: &str, base: &str, own: &str| format!("<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"{name}\"><w:name w:val=\"{name}\"/>{base}<w:pPr>{own}</w:pPr></w:style>");
    let styles = [style("Frame", "", &format!("{AROUND}<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"DEEBF7\"/>")), style("Open", "<w:basedOn w:val=\"Frame\"/>", "<w:pBdr><w:top w:val=\"nil\"/></w:pBdr>")].concat();
    let of = |name: &str, own: &str| format!("<w:pStyle w:val=\"{name}\"/>{own}");
    let body = [paragraph(&of("Frame", ""), "a"), paragraph(&of("Open", ""), "b"), paragraph(&of("Open", "<w:pBdr><w:left w:val=\"dotted\" w:sz=\"4\" w:space=\"0\" w:color=\"C00000\"/></w:pBdr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"auto\"/>"), "c")].concat();
    let bytes = styled(&styles, &body);
    let mut document = opened(&bytes).unwrap();
    assert_eq!(boxes(&document), ["lines=1pt,#000000 background=#deebf7", "line-right=1pt,#000000 line-below=1pt,#000000 line-left=1pt,#000000 background=#deebf7", "line-right=1pt,#000000 line-below=1pt,#000000 line-left=0.5pt,dotted,#c00000 room=0.4,1.4,0.4,0mm"]);
    // What the style says is not said again, and what it says otherwise is said beside it.
    boxed(&mut document, 0, "line-above=1pt,#000000 line-right=1pt,#000000 line-left=1pt,#000000");
    boxed(&mut document, 2, "line-right=1pt,#000000 line-below=1pt,#000000 line-left=1pt,#000000 background=#deebf7");
    let want = boxes(&document);
    let written = made(&document);
    let text = part(&written.bytes, "word/document.xml");
    assert_eq!(boxes(&opened(&written.bytes).unwrap()), want, "{text}");
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?} {:?}", written.lost, written.left);
    for there in ["<w:pStyle w:val=\"Frame\"/><w:pBdr><w:bottom w:val=\"nil\"/></w:pBdr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"auto\"/></w:pPr>", "<w:pPr><w:pStyle w:val=\"Open\"/></w:pPr><w:r><w:t>c</w:t>"] { assert!(text.contains(there), "{there}\n{text}"); }
    // In a list, a title and a cell as well.
    let document = blocks::read("---\nwrite: 2\n---\n\n{lines=1.5pt,double,#c00000 background=#102030 room=2,5,2,5mm}\n# one\n\n- {line-left=3pt,#000000}\n  two\n\n::: table\n::: row\n::: cell\n{background=#fff2cc}\nthree\n:::\n\n{line-below=0.75pt,#000000}\n&nbsp;\n").unwrap();
    let written = made(&document);
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?} {:?}", written.lost, written.left);
    // Room is told in whole points there.
    assert_eq!(boxes(&opened(&written.bytes).unwrap()), ["lines=1.5pt,double,#c00000 background=#102030 room=2.1,4.9,2.1,4.9mm", "line-left=3pt,#000000", "background=#fff2cc", "line-below=0.75pt,#000000"]);
}
