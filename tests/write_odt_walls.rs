//! How the cells of a table look in `.odt` files (000-APP-0378): read from the styles of cells, rows and tables, and written.
use super::*;
use crate::attributes;
use crate::walls::Walls;

/// The looks of all cells in words, a cell of several paragraphs once.
fn looks(document: &Document) -> Vec<String> {
    walls::cells(&document.paragraphs, 0..document.paragraphs.len(), 0).into_iter().map(|(cell, _)| { let mut words = Vec::new(); walls::Told::between(&Walls::default(), &document.walls(cell.walls)).words(&mut words); words.join(" ") }).collect()
}
fn style(name: &str, family: &str, says: &str) -> String { format!("<style:style style:name=\"{name}\" style:family=\"table{family}\"><style:table{family}-properties {says}/></style:style>") }
fn cell(style: &str, words: &str) -> String { format!("<table:table-cell{}><text:p>{words}</text:p></table:table-cell>", if style.is_empty() { String::new() } else { format!(" table:style-name=\"{style}\"") }) }
fn row(says: &str, cells: &str) -> String { format!("<table:table-row{says}>{cells}</table:table-row>") }
fn table(columns: &str, rows: &str) -> String { format!("<table:table table:name=\"T\" table:style-name=\"T\">{columns}{rows}</table:table><text:p/>") }
/// A file with these styles of its own, and this text.
fn file(styles: &str, body: &str) -> Vec<u8> {
    let bytes = holding(body);
    let content = part(&bytes, "content.xml");
    let all = format!("<office:automatic-styles>{styles}</office:automatic-styles>");
    let content = if content.contains("<office:automatic-styles/>") { content.replace("<office:automatic-styles/>", &all) } else { content.replace("</office:automatic-styles>", &all[25..]) };
    assert!(content.contains(styles), "{content}");
    with(&bytes, &[("content.xml", &content)])
}
fn says(document: &mut Document, words: &str, all: &str) {
    let at = document.paragraphs.iter().position(|p| p.text() == words).unwrap();
    let id = walls::Known::default().id(document, attributes::walls(all));
    let Some(Frame::Cell(cell)) = document.paragraphs[at].within.last_mut() else { panic!() };
    cell.walls = id;
    for paragraph in &mut document.paragraphs { paragraph.origin = None; }
}
const BARE: &str = "room=0,0,0,0mm";

#[test]
fn a_cells_style_says_its_lines_in_any_words() {
    let line = |says: &str| looks(&opened(&file(&style("A", "-cell", says), &table("<table:table-column/>", &row("", &cell("A", "a"))))).unwrap())[0].clone();
    for (says, want) in [
        ("fo:border=\"none\"", "lines=none"), ("", "lines=none"), ("fo:border=\"0.5pt solid #ff0000\"", "lines=0.5pt,#ff0000"),
        // A thousandth of a centimetre more or less is the same line, and one is never too thin to be seen.
        ("fo:border=\"0.035cm solid #000000\"", "lines=1pt,#000000"), ("fo:border=\"0.0007in solid #000000\"", "lines=0.125pt,#000000"), ("fo:border=\"0.06pt solid #000000\"", "lines=0.125pt,#000000"),
        ("fo:border=\"thin solid #000000\"", "lines=0.75pt,#000000"), ("fo:border=\"solid thick\"", "lines=3.75pt,#000000"), ("fo:border=\"1pt ridge #000000\"", "lines=1pt,#000000"),
        ("fo:border=\"1pt dotted #000000\"", "lines=1pt,dotted,#000000"), ("fo:border=\"1pt fine-dashed #000000\"", "lines=1pt,dashed,#000000"),
        // A double line is as wide as both and the room between them.
        ("fo:border=\"3pt double #000000\"", "lines=1pt,double,#000000"), ("fo:border=\"3pt double #000000\" style:border-line-width=\"0.5pt 1.5pt 1pt\"", "lines=1pt,double,#000000"),
        ("fo:border=\"1pt solid #000000\" fo:border-top=\"none\" fo:border-left=\"2pt solid #0000ff\"", "line-above=none line-right=1pt,#000000 line-below=1pt,#000000 line-left=2pt,#0000ff"),
        ("fo:border=\"0pt solid #000000\"", "lines=none"), ("fo:border=\"what is this\"", "lines=none"), ("fo:border=\"\"", "lines=none"),
    ] { assert_eq!(line(says), format!("{want} {BARE}"), "{says}"); }
    assert_eq!(line("fo:padding=\"1mm\" fo:padding-left=\"0.5in\" fo:background-color=\"#fff2cc\" style:vertical-align=\"middle\""), "lines=none background=#fff2cc stands=middle room=1,1,1,12.7mm");
    assert_eq!(line("fo:background-color=\"transparent\" style:vertical-align=\"automatic\""), format!("lines=none {BARE}"));
}

#[test]
fn rows_columns_and_tables_say_what_cells_do_not() {
    let styles = [
        style("T", "", "fo:background-color=\"#eeeeee\""), style("R", "-row", "style:min-row-height=\"10mm\" fo:background-color=\"#dddddd\""), style("S", "-row", "style:row-height=\"1in\""), style("Z", "-row", "style:min-row-height=\"0in\""),
        style("A", "-cell", "fo:border=\"1pt solid #000000\""), style("B", "-cell", "fo:background-color=\"#ff0000\""), style("C", "-cell", "style:vertical-align=\"bottom\""),
    ].concat();
    let rows = [row(" table:style-name=\"R\"", &[cell("A", "a"), cell("B", "b")].concat()), row(" table:style-name=\"S\" table:default-cell-style-name=\"A\"", &[cell("", "c"), cell("C", "d")].concat()), row(" table:style-name=\"Z\"", &[cell("", "e"), cell("", "f")].concat())].concat();
    let document = opened(&file(&styles, &table("<table:table-column/><table:table-column table:default-cell-style-name=\"C\"/>", &rows))).unwrap();
    // Of two cells that say different lines for one place the heavier is seen, and both have it.
    assert_eq!(looks(&document), [
        format!("lines=1pt,#000000 background=#dddddd height=10mm {BARE}"), format!("line-above=none line-right=none line-below=none line-left=1pt,#000000 background=#ff0000 height=10mm {BARE}"),
        format!("lines=1pt,#000000 background=#eeeeee height=exactly-25.4mm {BARE}"), format!("line-above=none line-right=none line-below=none line-left=1pt,#000000 background=#eeeeee stands=bottom height=exactly-25.4mm {BARE}"),
        format!("line-above=1pt,#000000 line-right=none line-below=none line-left=none background=#eeeeee {BARE}"), format!("lines=none background=#eeeeee stands=bottom {BARE}"),
    ]);
}

#[test]
fn what_is_said_otherwise_is_written_and_the_rest_stays() {
    let styles = [style("A", "-cell", "fo:border=\"0.0208in ridge #000000\" fo:padding=\"0.0382in\" fo:wrap-option=\"no-wrap\""), style("R", "-row", "style:min-row-height=\"0.5in\" fo:keep-together=\"always\"")].concat();
    let rows = [row(" table:style-name=\"R\"", &[cell("A", "a"), cell("A", "b")].concat()), row(" table:style-name=\"R\"", &[cell("A", "c"), cell("A", "d")].concat())].concat();
    let bytes = file(&styles, &table("<table:table-column/><table:table-column/>", &rows));
    let mut document = opened(&bytes).unwrap();
    assert_eq!(looks(&document)[0], "lines=1.5pt,#000000 height=12.7mm room=1,1,1,1mm");
    says(&mut document, "a", "line-above=0.5pt,double,#c00000 line-right=1.5pt,#000000 line-below=1.5pt,#000000 line-left=1.5pt,#000000 background=#102030 stands=bottom height=exactly-10mm room=1,5,1,1mm");
    says(&mut document, "b", "lines=1.5pt,#000000 height=exactly-10mm room=1,1,1,1mm");
    let want = looks(&document);
    let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?} {:?}", written.lost, written.left);
    assert_eq!(looks(&opened(&written.bytes).unwrap()), want);
    let content = part(&written.bytes, "content.xml");
    for there in [
        "fo:border-top=\"1.5pt double #c00000\" style:border-line-width-top=\"0.5pt 0.5pt 0.5pt\" fo:border-right=\"0.0208in ridge #000000\" fo:border-bottom=\"0.0208in ridge #000000\" fo:border-left=\"0.0208in ridge #000000\"",
        "fo:padding-top=\"0.0382in\" fo:padding-right=\"5mm\" fo:padding-bottom=\"0.0382in\" fo:padding-left=\"0.0382in\"", "fo:wrap-option=\"no-wrap\"", "fo:keep-together=\"always\" style:row-height=\"10mm\"", &styles,
    ] { assert!(content.contains(there), "{there}\n{content}"); }
    // The other cells have the style they had.
    assert_eq!(content.matches("table:style-name=\"A\"").count(), 3);
}

#[test]
fn a_table_of_ours_comes_back() {
    let text = "---\nwrite: 2\n---\n\n::: table lines=1pt,#000000 room=0.5,2,0.5,2mm\n::: row head\n::: cell height=12mm background=#1f4e79\na\n::: cell background=none\nb\n::: row\n::: cell height=exactly-8mm\nc\n::: cell lines=0.75pt,double,#008000 stands=middle\nd\n:::\n";
    let document = blocks::read(text).unwrap();
    let written = odt::write(&document, None, NONE, NOWHERE).unwrap();
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?} {:?}", written.lost, written.left);
    assert_eq!(looks(&opened(&written.bytes).unwrap()), looks(&document));
    let content = part(&written.bytes, "content.xml");
    for there in ["fo:border=\"2.25pt double #008000\" style:border-line-width=\"0.75pt 0.75pt 0.75pt\"", "style:min-row-height=\"12mm\"", "style:row-height=\"8mm\""] { assert!(content.contains(there), "{there}\n{content}"); }
}

/// Columns whose widths are only parts of the table's have those parts of it, or of the text.
#[test]
fn columns_have_parts_of_a_table() {
    let columns = |table_says: &str| {
        let styles = [style("T", "", table_says), style("A", "-column", "style:rel-column-width=\"1*\""), style("B", "-column", "style:rel-column-width=\"3*\"")].concat();
        let document = opened(&file(&styles, &table("<table:table-column table:style-name=\"A\"/><table:table-column table:style-name=\"B\"/>", &row("", &[cell("", "a"), cell("", "b")].concat())))).unwrap();
        let Some(Frame::Cell(cell)) = document.paragraphs[0].within.last() else { panic!() };
        { let own = document.spread(cell.spread).unwrap(); (own.columns.clone(), own.part) }
    };
    assert_eq!(columns("style:width=\"100mm\" table:align=\"left\""), (vec![250, 750], false));
    let (parts, part) = columns("table:align=\"margins\"");
    assert_eq!(parts[1] / parts[0].max(1), 3, "{parts:?} {part}");
}
