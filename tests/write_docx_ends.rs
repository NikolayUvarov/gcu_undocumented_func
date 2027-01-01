//! Heads and feet of pages in `.docx` files (258-APP-0363): what is read of them, how they are changed, made and taken off, and
//! which pages of a file have which, for tests/write_docx_host.rs.
use super::*;
use crate::docx::ends::known;
use crate::ends::{End, Ends, Stands, ENDS};

/// The first pages of two sections.
const PAGES: [Stands; 6] = { const fn page(section: usize, first: bool, number: u32) -> Stands { Stands { section, first, number: Some(number) } } [page(0, true, 1), page(0, false, 2), page(0, false, 3), page(1, true, 4), page(1, false, 5), page(1, false, 6)] };
const HEAD: End = ENDS[0];
const FOOT: End = ENDS[1];
const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

fn words(words: &str) -> String { format!("<w:p><w:r><w:t>{words}</w:t></w:r></w:p>") }
fn field(says: &str) -> String { format!("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>{says}</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>") }
fn names(kind: &str, on: &str, id: &str) -> String { format!("<w:{kind}Reference w:type=\"{on}\" r:id=\"{id}\"/>") }
const PAPER: &str = "<w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"567\" w:footer=\"340\" w:gutter=\"0\"/>";
fn section(names: &str, more: &str) -> String { format!("<w:sectPr>{names}{PAPER}{more}</w:sectPr>") }
/// The end of a section within the text.
fn turn(section: &str) -> String { format!("<w:p><w:pPr>{section}</w:pPr></w:p>") }

/// A file with heads and feet as another program has them: `parts` are named `header1`, `footer2` and so on, and each is led to
/// by that name.
fn file(body: &str, parts: &[(&str, &str)], even: bool) -> Vec<u8> {
    let empty = made(&Document { paragraphs: vec![Paragraph::default()], ..Document::default() }).bytes;
    let [text, relations, types, settings] = ["word/document.xml", "word/_rels/document.xml.rels", "[Content_Types].xml", "word/settings.xml"].map(|name| part(&empty, name));
    let kind = |name: &str| if name.starts_with("header") { "header" } else { "footer" };
    let text = [&text[..text.find("<w:body>").unwrap() + 8], body, "</w:body></w:document>"].concat();
    let relations = relations.replace("</Relationships>", &(parts.iter().map(|(name, _)| format!("<Relationship Id=\"{name}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{}\" Target=\"{name}.xml\"/>", kind(name))).collect::<String>() + "</Relationships>"));
    let types = types.replace("</Types>", &(parts.iter().map(|(name, _)| format!("<Override PartName=\"/word/{name}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{}+xml\"/>", kind(name))).collect::<String>() + "</Types>"));
    let settings = if even { settings.replace("<w:defaultTabStop", "<w:evenAndOddHeaders/><w:defaultTabStop") } else { settings };
    let own: Vec<(String, String)> = parts.iter().map(|(name, inside)| { let root = if kind(name) == "header" { "hdr" } else { "ftr" }; (format!("word/{name}.xml"), format!("<w:{root} {W}>{inside}</w:{root}>")) }).collect();
    let mut all = vec![("word/document.xml", text.as_str()), ("word/_rels/document.xml.rels", &relations), ("[Content_Types].xml", &types), ("word/settings.xml", &settings)];
    all.extend(own.iter().map(|(name, text)| (name.as_str(), text.as_str())));
    with(&empty, &all)
}

/// The words of each head and foot, those that are there.
fn told(document: &Document) -> Vec<String> {
    let ends = Ends::new(document);
    ENDS.iter().filter_map(|&end| Some(format!("{}: {}", end.name(), document.paragraphs[ends.get(end)?].iter().map(|p| p.rich.spans().map(|(range, look)| match document.get(look.object) { Some(Thing::Count(Count::Page)) => "#", Some(Thing::Count(Count::Pages)) => "##", _ => &p.rich.text[range] }.to_string()).collect::<String>()).collect::<Vec<_>>().join("|")))).collect()
}
/// What is in the file after a change, which loses nothing; the document read of it says the same.
fn after(document: &Document) -> (Vec<u8>, Document) {
    let written = made(document);
    assert!(written.lost.is_none(), "{:?}", written.left);
    let again = opened(&written.bytes).unwrap();
    // And again, left as it is.
    let more = made(&again);
    assert!(more.lost.is_none() && more.left.is_empty(), "{:?}", more.left);
    assert_eq!(others(&more.bytes, &written.bytes), [] as [&str; 0]);
    (written.bytes, again)
}
fn typed(editor: &mut Editor, words: &str) { for c in words.chars() { editor.typed(c).unwrap(); } }
/// Words put at the beginning of a head or a foot.
fn put(document: &mut Document, end: End, words: &str) {
    let at = Ends::new(document).get(end).unwrap().start;
    let look = document.paragraphs[at].rich.look(0);
    let mut new = Rich::default();
    new.push(words, Look { object: 0, ..look });
    let p = &mut document.paragraphs[at];
    p.rich.replace(0..0, &new);
    p.origin = None;
}
/// The names of all parts of a file that are not as another file has them.
fn others(a: &[u8], b: &[u8]) -> Vec<String> {
    let all = |bytes: &[u8]| package::Files::open(bytes, 1 << 26, "broken").unwrap().archive.entries().map(|entry| (entry.name.to_string(), part(bytes, entry.name))).collect::<std::collections::BTreeMap<_, _>>();
    let (a, b) = (all(a), all(b));
    a.keys().chain(b.keys()).filter(|name| a.get(*name) != b.get(*name)).cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect()
}
fn has(bytes: &[u8], name: &str) -> bool { package::Files::open(bytes, 1 << 26, "broken").unwrap().has(name) }

#[test]
fn they_are_read() {
    let body = words("Text") + &section(&(names("header", "default", "header1") + &names("footer", "default", "footer1") + &names("header", "first", "header2") + &names("header", "even", "header3")), "<w:titlePg/>");
    let foot = format!("<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr>{}<w:r><w:t xml:space=\"preserve\"> of </w:t></w:r>{}</w:p>", field(" PAGE  \\* MERGEFORMAT "), "<w:fldSimple w:instr=\" NUMPAGES \"><w:r><w:t>9</w:t></w:r></w:fldSimple>");
    let bytes = file(&body, &[("header1", &(words("Of all") + &words("Two"))), ("footer1", &foot), ("header2", &words("Of the first")), ("header3", &words("Of even ones"))], true);
    let document = opened(&bytes).unwrap();
    // The first page has no foot of its own in the file, nor have the even ones, so these have none: that is what it says.
    assert_eq!(told(&document), ["page-head: Of all|Two", "page-foot: # of ##", "first-page-head: Of the first", "first-page-foot: ", "even-page-head: Of even ones", "even-page-foot: "]);
    assert_eq!((document.paper.ends, document.source.beside.is_empty()), ([100, 60], true));
    assert_eq!(all(&document.clone().loosened(false))[3], "Body Centre below=8pt page false [page-foot] \"\u{fffc}\" Count(Page) | \" of \" | \"\u{fffc}\" Count(Pages)");
    // No number is put on its pages that the file has not.
    assert!(document.source.dressed);
    // Without the ticks the pages have what all have.
    let plain = opened(&file(&body.replace("<w:titlePg/>", ""), &[("header1", &words("Of all")), ("footer1", &foot), ("header2", &words("Of the first")), ("header3", &words("Of even ones"))], false)).unwrap();
    assert_eq!(told(&plain), ["page-head: Of all", "page-foot: # of ##"]);
    // Nobody changed anything: every byte stays, those of what is not shown too.
    for document in [document, plain] { let bytes = document.source.package.clone(); let written = made(&document); assert!(written.lost.is_none() && written.left.is_empty()); assert_eq!(others(&written.bytes, &bytes), [] as [&str; 0]); }
}

#[test]
fn a_number_in_a_frame_stands_where_the_frame_is() {
    let framed = |more: &str| format!("<w:p><w:pPr><w:framePr w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"margin\" w:xAlign=\"right\" w:y=\"1\"/>{more}</w:pPr>{}</w:p>", field("PAGE"));
    for (more, align) in [("", Align::Right), ("<w:jc w:val=\"center\"/>", Align::Centre)] {
        let mut document = opened(&file(&(words("Text") + &section(&names("footer", "default", "footer1"), "")), &[("footer1", &framed(more))], false)).unwrap();
        assert_eq!((document.paragraphs[1].align, told(&document)), (align, vec!["page-foot: #".to_string()]));
        put(&mut document, FOOT, "Page ");
        let (bytes, again) = after(&document);
        assert!(part(&bytes, "word/footer1.xml").contains("<w:framePr"));
        assert_eq!((again.paragraphs[1].align, told(&again)), (align, vec!["page-foot: Page #".to_string()]));
    }
    // In the text a frame is no place for a side.
    assert_eq!(opened(&file(&(framed("") + &section("", "")), &[], false)).unwrap().paragraphs[0].align, Align::Own);
}

#[test]
fn a_change_stays_in_its_part() {
    let body = words("Text") + &section(&(names("header", "default", "header1") + &names("footer", "default", "footer1")), "");
    let head = words("One") + "<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"1\" w:color=\"auto\"/></w:pBdr></w:pPr><w:r><w:t>Two</w:t></w:r></w:p>";
    let bytes = file(&body, &[("header1", &head), ("footer1", &format!("<w:p>{}</w:p>", field("PAGE")))], false);
    let mut document = opened(&bytes).unwrap();
    put(&mut document, HEAD, "New ");
    let (now, again) = after(&document);
    assert_eq!(told(&again), ["page-head: New One|Two", "page-foot: #"]);
    assert_eq!(others(&now, &bytes), ["word/header1.xml"]);
    let header = part(&now, "word/header1.xml");
    assert!(header.contains("New One") && header.contains(&head[head.find("<w:p><w:pPr>").unwrap()..]), "{header}");
    // A change in the text leaves them.
    let mut document = opened(&bytes).unwrap();
    document.paragraphs[0].rich.push("!", Look::default());
    document.paragraphs[0].origin = None;
    assert_eq!(others(&after(&document).0, &bytes), ["word/document.xml"]);
}

#[test]
fn new_ones_get_parts_of_their_own() {
    // A new document, and a file of another program that has none.
    for bytes in [None, Some(file(&(words("Text") + "<w:p/>" + &section("", "<w:cols w:space=\"708\"/>")), &[], false)), Some(file(&words("Text"), &[], false))] {
        let mut editor = Editor::new(bytes.as_ref().map_or_else(|| Document { paragraphs: vec![Paragraph::default()], ..Document::default() }, |bytes| opened(bytes).unwrap()));
        editor.head(None, false).unwrap();
        typed(&mut editor, "The head");
        editor.head(None, true).unwrap();
        let (_, again) = after(&editor.document);
        assert_eq!(told(&again), ["page-head: The head", "page-foot: #"]);
        // With those of the first page and of even ones.
        editor.heads([true, true], paper::Paper { ends: [50, 70], ..editor.document.paper }).unwrap();
        let (now, again) = after(&editor.document);
        assert_eq!(told(&again), ["page-head: The head", "page-foot: #", "first-page-head: ", "first-page-foot: ", "even-page-head: The head", "even-page-foot: #"]);
        assert_eq!(again.paper.ends, [50, 70]);
        let text = part(&now, "word/document.xml");
        assert_eq!((text.matches("Reference ").count(), text.matches("<w:titlePg/>").count(), part(&now, "word/settings.xml").matches("<w:evenAndOddHeaders/>").count()), (6, 1, 1), "{text}");
        // And without them again, in that file.
        let mut editor = Editor::new(again);
        editor.heads([false, false], editor.document.paper).unwrap();
        let (now, again) = after(&editor.document);
        assert_eq!(told(&again), ["page-head: The head", "page-foot: #"]);
        // What no page shows now has no words left in the file.
        let text = part(&now, "word/document.xml");
        assert_eq!((text.contains("<w:titlePg"), part(&now, "word/settings.xml").contains("<w:evenAndOddHeaders")), (false, false), "{text}");
        assert_eq!((1..=6).filter(|n| has(&now, &format!("word/header{n}.xml")) && part(&now, &format!("word/header{n}.xml")).contains("The head")).count(), 1);
    }
}

#[test]
fn what_is_taken_off_is_not_in_the_file() {
    let body = words("Text") + &section(&(names("header", "default", "header1") + &names("footer", "default", "footer1")), "");
    let bytes = file(&body, &[("header1", &words("A secret")), ("footer1", &words("Foot"))], false);
    let mut document = opened(&bytes).unwrap();
    document.paragraphs.retain(|p| ends::of(p) != Some(HEAD));
    let (now, again) = after(&document);
    assert_eq!(told(&again), ["page-foot: Foot"]);
    assert!(!part(&now, "word/document.xml").contains("w:headerReference"));
    assert!(!part(&now, "word/header1.xml").contains("secret"));
}

#[test]
fn a_page_without_its_own_gets_what_it_had() {
    // The file's first page has a head of its own alone: the foot that all pages get then is no foot of the first one there,
    // unless it has it again.
    let body = words("Text") + &section(&names("header", "first", "header1"), "<w:titlePg/>");
    let bytes = file(&body, &[("header1", &words("First"))], false);
    let mut document = opened(&bytes).unwrap();
    assert_eq!(told(&document), ["first-page-head: First"]);
    document.paragraphs.push(Paragraph { within: vec![Frame::End(FOOT)], rich: { let mut rich = Rich::default(); rich.push("All", Look::default()); rich }, ..Paragraph::default() });
    let written = made(&document);
    assert!(written.lost.is_none() && written.left.is_empty(), "{:?}", written.left);
    let again = opened(&written.bytes).unwrap();
    // In the order of the document they stand after what was there.
    let mut now = told(&again);
    now.sort();
    assert_eq!(now, ["first-page-foot: All", "first-page-head: First", "page-foot: All"]);
}

#[test]
fn other_sections_keep_theirs() {
    let first = turn(&section(&(names("header", "default", "header1") + &names("footer", "default", "footer1")), ""));
    let second = (0..5).map(|n| words(&format!("Much text {n}"))).collect::<String>() + &turn(&section(&names("header", "default", "header2"), ""));
    let last = words("End") + &section(&names("header", "default", "header3"), "");
    let parts = [("header1", words("Of the first")), ("footer1", format!("<w:p>{}</w:p>", field("PAGE"))), ("header2", words("Of the second")), ("header3", words("Of the last"))];
    let parts: Vec<(&str, &str)> = parts.iter().map(|(name, text)| (*name, text.as_str())).collect();
    let bytes = file(&(words("Title") + &first + &second + &last), &parts, false);
    let document = opened(&bytes).unwrap();
    // Most of the text is in the second section, and the first page is the first section's.
    assert_eq!(told(&document), ["page-head: Of the second", "page-foot: #", "first-page-head: Of the first"]);
    assert_eq!(document.source.beside, []);
    // That of the last section stands beside these, and each page has its own.
    assert_eq!(document.paragraphs.iter().filter(|p| ends::others(p)).map(|p| p.text().to_string()).collect::<Vec<_>>(), ["Of the last"]);
    let ends = known(&document);
    let has = |section: usize| ends.get(ends.on(&Stands { section, first: false, number: Some(9) }, false).unwrap()).map(|range| document.paragraphs[range.start].text().to_string()).unwrap();
    assert_eq!([0, 1, 2].map(has), ["Of the first", "Of the second", "Of the last"]);
    let edit = |change: &dyn Fn(&mut Document)| { let mut document = document.clone(); change(&mut document); after(&document) };
    // The words of the paragraph that a section ends with are the section's.
    let ended = |section: &str, text: &str| format!("<w:p><w:pPr>{section}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>");
    let body = ended(&section(&names("header", "default", "header1"), ""), "Many words that are of the first section") + &words("Few of the last") + &section(&names("header", "default", "header2"), "");
    assert_eq!(told(&opened(&file(&body, &parts, false)).unwrap()), ["page-head: Of the first"]);
    // Those behind a text box in it too.
    let boxed = body.replace("<w:r><w:t>Many words", "<w:r><w:pict><v:shape xmlns:v=\"urn:schemas-microsoft-com:vml\"><v:textbox><w:txbxContent><w:p><w:r><w:t>In</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r><w:r><w:t>Many words");
    assert_eq!(told(&opened(&file(&boxed, &parts, false)).unwrap()), ["page-head: Of the first"]);
    // All of it comes from the reader, also where no part is named for the first page, which then has nothing at its foot.
    let bare = words("Title") + &turn(&section(&(names("header", "default", "header1") + &names("footer", "default", "footer1") + &names("header", "first", "header2")), "<w:titlePg/>")) + &words("Much more text than before") + &section(&names("header", "default", "header3"), "");
    for bytes in [&bytes, &file(&bare, &parts, false), &file(&bare, &parts, true)] { let read = files::read(bytes); assert_eq!(format!("{:?}", wire::take(&wire::put(&read))), format!("{read:?}")); }
    assert_eq!(told(&opened(&file(&bare, &parts, false)).unwrap()), ["page-head: Of the last", "page-foot: #", "first-page-head: Of the second", "first-page-foot: "]);
    // A change goes into the part, and the sections stay as they are.
    let (now, again) = edit(&|document| put(document, HEAD, "New: "));
    assert_eq!(told(&again), ["page-head: New: Of the second", "page-foot: #", "first-page-head: Of the first"]);
    assert_eq!(others(&now, &bytes), ["word/header2.xml"]);
    // A foot that is taken off is another section's too: the main one gets an empty one, which those after it have from it.
    let (now, again) = edit(&|document| document.paragraphs.retain(|p| ends::of(p) != Some(FOOT)));
    assert!(told(&again).iter().all(|one| !one.starts_with("page-foot: #")), "{:?}", told(&again));
    assert_eq!(part(&now, "word/header3.xml"), part(&bytes, "word/header3.xml"));
    // The last section still has its own head after all.
    let text = part(&now, "word/document.xml");
    assert!(text[text.rfind("<w:sectPr").unwrap()..].contains("r:id=\"header3\""), "{text}");
}

#[test]
fn notes_and_comments_are_not_in_them() {
    let mut editor = Editor::new(files::read(b"---\nwrite: 2\n---\n\nText[^1].\n\n[^1]: A note.\n\n[^page-head]: The head\n").unwrap().0);
    let head = Ends::new(&editor.document).get(HEAD).unwrap().start;
    let note = editor.document.paragraphs[0].rich.spans().find(|(_, look)| look.object != 0).unwrap().1;
    let mut sign = Rich::default();
    sign.push("\u{fffc}", note);
    editor.document.paragraphs[head].rich.replace(3..3, &sign);
    let written = made(&editor.document);
    assert!(written.lost.is_none());
    assert_eq!(written.left, [("notes in the heads and feet of pages".to_string(), 1)]);
    assert_eq!(told(&opened(&written.bytes).unwrap()), ["page-head: The head"]);
    let (document, _) = files::read(b"---\nwrite: 2\n---\n\nText.\n\n[^page-head]: The head\n").unwrap();
    // The editor puts none there, and a text may have it.
    let mut editor = Editor::new(document);
    let head = Ends::new(&editor.document).get(HEAD).unwrap().start;
    editor.select(Place { paragraph: head, at: 0 }, Place { paragraph: head, at: 3 });
    assert!(editor.comment(Remark::new("Ann", "2026-12-30T10:00:00Z", "Which?")).is_err());
    let document = &mut editor.document;
    let id = document.number();
    document.comments.insert(id, Comment { said: vec![Remark::new("Ann", "2026-12-30T10:00:00Z", "Which?")], done: false });
    let said = document.say(vec![id]);
    for run in &mut document.paragraphs[head].rich.runs { run.look.said = said; }
    let written = made(&editor.document);
    assert!(written.lost.is_none() && !has(&written.bytes, "word/comments.xml"));
    assert_eq!(written.left, [("comments in the heads and feet of pages".to_string(), 1)]);
}

/// Pictures in them are shown, one that is a ground for the page as well (000-APP-0381).
#[test]
fn a_picture_behind_the_page_is_seen() {
    let drawn = |behind: u8| format!("<w:p><w:r><w:drawing><wp:anchor xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" behindDoc=\"{behind}\"><wp:extent cx=\"720000\" cy=\"360000\"/><wp:docPr id=\"1\" name=\"a\"/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"p\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:blipFill><a:blip r:embed=\"rId1\"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r><w:r><w:t>Words</w:t></w:r></w:p>");
    for behind in [0, 1] {
        let bytes = file(&(words("Text") + &section(&names("header", "default", "header1"), "")), &[("header1", &drawn(behind))], false);
        let bytes = with(&bytes, &[("word/_rels/header1.xml.rels", "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/a.png\"/></Relationships>"), ("word/media/a.png", "none")]);
        let mut document = opened(&bytes).unwrap();
        assert!(document.things.iter().any(|thing| matches!(thing, Thing::Image { from, site: Some(site), .. } if from == "word/media/a.png" && site.wrap == if behind > 0 { site::Wrap::Behind } else { site::Wrap::Over })));
        assert_eq!(document.source.beside, []);
        // It stays through a change of the words beside it.
        let at = Ends::new(&document).get(HEAD).unwrap().start;
        document.paragraphs[at].rich.push("!", Look::default());
        document.paragraphs[at].origin = None;
        let (now, _) = after(&document);
        assert!(part(&now, "word/header1.xml").contains("r:embed=\"rId1\"") && has(&now, "word/_rels/header1.xml.rels"));
    }
}

/// Heads and feet made, changed and taken off at random in a file of two sections: what is read again is what was written.
#[test]
fn any_change_comes_back() {
    let first = turn(&section(&(names("header", "default", "header1") + &names("footer", "first", "footer1")), "<w:titlePg/>"));
    let bytes = file(&(words("Title") + &first + &words("More text than before") + &section(&names("header", "even", "header2"), "")), &[("header1", &words("One")), ("footer1", &words("Two")), ("header2", &words("Three"))], true);
    let mut lost = 0;
    for seed in 1..=rounds(400) {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut editor = Editor::new(if dice.roll(3) == 0 { Document { paragraphs: vec![Paragraph::default()], ..Document::default() } } else { opened(&bytes).unwrap() });
        for _ in 0..1 + dice.roll(5) {
            match dice.roll(4) {
                0 => { let own = [dice.roll(2) == 0, dice.roll(2) == 0]; editor.heads(own, editor.document.paper).unwrap(); }
                1 => { let (page, foot) = (*dice.one(&PAGES), dice.roll(2) == 0); let own = known(&editor.document).on(&page, foot); editor.head(own, foot).unwrap(); typed(&mut editor, "w"); }
                2 => { let own = known(&editor.document).on(dice.one(&PAGES), true); editor.counted([Count::Page, Count::Pages][dice.roll(2)], own).unwrap(); }
                _ => { let end = *dice.one(&ENDS); editor.document.paragraphs.retain(|p| ends::of(p) != Some(end)); editor = Editor::new(editor.document.clone()); }
            }
        }
        // What any page has, before and after: pages may have it by other words.
        let pages = |document: &Document| { let ends = known(document); PAGES.map(|page| [false, true].map(|foot| ends.on(&page, foot).and_then(|end| ends.get(end)).map_or(String::new(), |range| document.paragraphs[range].iter().map(|p| p.text().to_string()).collect::<Vec<_>>().join("|")))) };
        let written = made(&editor.document);
        let again = opened(&written.bytes).unwrap();
        lost += usize::from(!written.left.is_empty());
        assert!(written.lost.is_none(), "seed {seed}");
        if written.left.is_empty() { assert_eq!(pages(&again), pages(&editor.document), "seed {seed}\n{}", part(&written.bytes, "word/document.xml")); }
        let more = made(&again);
        assert!(more.lost.is_none() && more.left.is_empty() && others(&more.bytes, &written.bytes).is_empty(), "seed {seed}");
    }
    assert_eq!(lost, 0, "what the sections could not say");
}

/// Numbers of pages that are not as the file says are told of, and nothing of it is changed.
#[test]
fn numbers_of_other_kinds_are_told() {
    let numbers = |more: &str| names("footer", "default", "footer1") + "<!---->" + more;
    let foot = format!("<w:p>{}</w:p>", field("PAGE"));
    let beside = |body: &str, foot: &str| { let bytes = file(body, &[("footer1", foot)], false); let document = opened(&bytes).unwrap(); assert_eq!(others(&made(&document).bytes, &bytes), [] as [&str; 0]); document.source.beside };
    let one = |more: &str| words("Text") + &section(&numbers(more), "");
    for (more, told) in [("", false), ("<w:pgNumType/>", false), ("<w:pgNumType w:start=\"1\"/>", false), ("<w:pgNumType w:start=\"0\"/>", false), ("<w:pgNumType w:fmt=\"decimal\"/>", false), ("<w:pgNumType w:fmt=\"lowerRoman\" w:start=\"1\"/>", false), ("<w:pgNumType w:fmt=\"hebrew1\"/>", true), ("<w:pgNumType w:chapStyle=\"1\"/>", true)] {
        assert_eq!(beside(&one(more), &foot), if told { vec![("other digits for the numbers of pages, or numbers of chapters with them".to_string(), 1)] } else { vec![] }, "{more}");
        // No page shows a number.
        assert!(beside(&one(more), &words("Foot")).is_empty());
    }
}
