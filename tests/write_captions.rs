//! Captions of pictures and tables, and the numbers in them (258-APP-0372): what they count, how they are put in, how files have
//! them, and where they stand on the pages, for tests/write_screen_host.rs.
use super::*;
use crate::editing::Editor;
use crate::package::Files;
use crate::ruled::pages;
use crate::series::{self, Of};

const FRONT: &str = "---\nwrite: 2\n---\n\n";
fn text(s: &Screen) -> String { let text = super::text(s); text.strip_prefix(FRONT).map_or(text.clone(), Into::into) }
fn own(text: &str) -> Document { files::read(format!("{FRONT}{text}").as_bytes()).unwrap().0 }
/// Paragraphs that have a number, with the numbers as they are seen.
fn told(document: &Document) -> Vec<String> {
    let has = |p: &&Paragraph| p.rich.runs.iter().any(|run| matches!(document.get(run.look.object), Some(Thing::Nth { .. })));
    document.paragraphs.iter().filter(has).map(|p| p.rich.spans().map(|(range, look)| match document.get(look.object) { Some(Thing::Nth { is, .. }) => series::shown(*is), _ => p.rich.text[range].to_string() }).collect()).collect()
}
pub fn body(file: &[u8]) -> String {
    let files = Files::open(file, 1 << 26, "broken").unwrap();
    String::from_utf8(files.read("word/document.xml").unwrap().or_else(|| files.read("content.xml").unwrap()).unwrap()).unwrap()
}
/// The file of a document, in which nothing is lost; with what is told of it.
fn made(document: &Document, format: Format) -> (Vec<u8>, Vec<String>) {
    let written = files::written(document, format, None, &|_, _| None, &|_| Vec::new()).unwrap();
    assert!(written.lost.is_none(), "{:?}", written.left);
    (written.bytes, written.left.iter().map(|(what, _)| what.clone()).collect())
}
pub fn read(file: &[u8]) -> Document { let mut document = files::read(file).unwrap().0; document.source.package = file.to_vec(); document }
/// Another text in a file.
pub fn with(file: &[u8], change: &dyn Fn(String) -> String) -> Vec<u8> {
    let files = Files::open(file, 1 << 26, "broken").unwrap();
    let mut out = crate::deflate::Archive::new(None);
    for entry in files.archive.entries() { let bytes = files.read(entry.name).unwrap().unwrap(); out.file(entry.name, entry.name != "mimetype"); out.write(&if matches!(entry.name, "word/document.xml" | "content.xml") { change(String::from_utf8(bytes).unwrap()).into_bytes() } else { bytes }); }
    out.finish()
}
pub const BOTH: [Format; 2] = [Format::Docx, Format::Odt];
const THREE: &str = "![a](a.png)\n\n{.caption}\nFigure [#]{.number of=\"Figure\"}. One\n\n![b](b.png)\n\n{.caption}\nFigure [#]{.number of=\"Figure\"}. Two\n\n{.caption}\nTable [#]{.number of=\"Table\"}. All\n\n| a | b |\n| --- | --- |\n| c | d |\n\nSee [#]{.number of=\"Figure\"} of them.\n";

#[test]
fn numbers_count_their_series() {
    let document = own(THREE);
    assert_eq!(told(&document), ["Figure 1. One", "Figure 2. Two", "Table 1. All", "See 3 of them."]);
    assert_eq!(writing::write(&document).text, format!("{FRONT}{THREE}"));
    // One series in large and small letters; two side by side; in a note, a head and a foot the last one before them.
    let document = own("[#]{.number of=\"A\"} [#]{.number of=\"a\"}[#]{.number of=\"A\"} b[^n]\n\n[#]{.number of=\"a\"}\n\n[^n]:\n    [#]{.number of=\"A\"} and [#]{.number of=\"B\"}\n");
    assert_eq!(told(&document), ["1 23 b\u{FFFC}", "4", "4 and ?"]);
    // A name is letters, digits and `_`; without one, or in a text that is not ours, these are the words they are.
    for text in ["[#]{.number of=\"a b\"}", "[#]{.number of=\"1\"}", "[#]{.number}", "[#]{.number of=\"\"}"] { assert!(told(&own(text)).is_empty(), "{text}"); }
    assert!(told(&files::read(b"[#]{.number of=\"A\"}\n").unwrap().0).is_empty());
    assert_eq!(["Figure", " My  own ", "Abb.", "1a", "a-b", "", "a\"b"].map(series::named), [Some("Figure".into()), Some("My_own".into()), Some("Abb.".into()), None, None, None, None]);
    assert!(series::named(&"a".repeat(41)).is_none());
    // What was taken out is not counted; what came is.
    let document = own("a [[#]{.number of=\"A\"}]{.deletion author=\"B\"} [#]{.number of=\"A\"} [[#]{.number of=\"A\"}]{.insertion author=\"B\"}\n");
    assert_eq!(told(&document), ["a 1 1 2"]);
}

#[test]
fn a_caption_is_put_in() {
    let mut s = open(&format!("{FRONT}![a](a.png)\n\ntext\n\n| a | b |\n| --- | --- |\n| c | d |\n"));
    s.editor.put_cursor(0, 0);
    menu(&mut s, "Insert", "Caption");
    has(&mut s, "Figure");
    typed(&mut s, "\tOne");
    press(&mut s, KEY_ENTER);
    assert_eq!(text(&s), "![a](a.png)\n\n{.caption}\nFigure [#]{.number of=\"Figure\"}. One\n\ntext\n\n| a | b |\n| --- | --- |\n| c | d |\n");
    assert!(said(&mut s).contains("KIND=Caption"), "{}", said(&mut s));
    assert!(page(&mut s, 60, 30).iter().any(|row| row.contains("Figure 1. One")));
    // Enter at its end begins a text again.
    typed(&mut s, "\nb");
    assert!(text(&s).contains("One\n\nb\n\ntext"), "{}", text(&s));
    // Of a table above it.
    let last = s.editor.document.paragraphs.len() - 1;
    s.editor.put_cursor(last, 0);
    menu(&mut s, "Insert", "Caption");
    has(&mut s, "Table");
    press(&mut s, KEY_ENTER);
    assert!(text(&s).ends_with("text\n\n{.caption}\nTable [#]{.number of=\"Table\"}\n\n| a | b |\n| --- | --- |\n| c | d |\n"), "{}", text(&s));
    // One that has its number gets no other; one that has none gets it before its words.
    assert_eq!(s.editor.caption("Table", "", true), Err("This caption has its number"));
    let mut s = open(&format!("{FRONT}{{.caption}}\nWords\n"));
    menu(&mut s, "Insert", "Caption");
    assert!(!page(&mut s, 80, 30).iter().any(|row| row.contains("What it says")));
    press(&mut s, KEY_ENTER);
    assert_eq!(text(&s), "{.caption}\nFigure [#]{.number of=\"Figure\"}. Words\n");
    // Where there is neither, it stands at the cursor.
    let mut e = Editor::new(own("ab\n"));
    e.put_cursor(0, 1);
    assert_eq!(e.caption("My own", "x", false), Ok(()));
    assert_eq!(writing::piece(&e.document), format!("{FRONT}a\n\n{{.caption}}\nMy own [#]{{.number of=\"My_own\"}}. x\n\nb\n"));
    assert!(e.caption("1", "", false).is_err() && Editor::new(own("```\na\n```\n")).caption("A", "", false).is_err());
    // The word is that of the last one of its sort, else by the tongue of the text.
    for (text, picture, table) in [("a\n", "Figure", "Table"), ("Слова\n", "Рисунок", "Таблица"), ("![a](a.png)\n\n{.caption}\nPlate [#]{.number of=\"Plate\"}\n", "Plate", "Table"), ("Слова\n\n{.caption}\nФото. [#]{.number of=\"Фото.\"}\n\n![a](a.png)\n", "Фото.", "Таблица")] {
        let document = own(text);
        assert_eq!([Of::Picture, Of::Table].map(|of| series::usual(&document, of)), [picture, table], "{text}");
    }
}

#[test]
fn numbers_follow_what_is_done() {
    let mut s = open(&format!("{FRONT}{THREE}"));
    let first = |s: &Screen| told(&s.editor.document);
    let was = first(&s);
    // One more before all: those after it are others, and are what they were after a step back.
    s.editor.put_cursor(0, 0);
    assert_eq!(s.editor.caption("Figure", "New", true), Ok(()));
    assert_eq!(first(&s), ["Figure 1. New", "Figure 2. One", "Figure 3. Two", "Table 1. All", "See 4 of them."]);
    assert!(s.editor.undo(false));
    assert_eq!(first(&s), was);
    assert!(s.editor.undo(true));
    assert_eq!(first(&s)[4], "See 4 of them.");
    s.editor.undo(false);
    // One taken out, and put in again elsewhere.
    s.editor.go(Place { paragraph: 1, at: 0 }, false);
    s.editor.go(Place { paragraph: 2, at: 0 }, true);
    let taken = s.editor.taken().unwrap();
    s.editor.erase(false, false).unwrap();
    assert_eq!(first(&s), ["Figure 1. Two", "Table 1. All", "See 2 of them."]);
    let last = s.editor.document.paragraphs.len() - 1;
    s.editor.put_cursor(last, 0);
    s.editor.paste(&taken).unwrap();
    assert_eq!(first(&s)[2..], ["Figure 2. One", "See 3 of them."], "{:?}", first(&s));
    // Recorded: what is taken out is counted no more, but stands there; taken back, all is as it was.
    let mut e = Editor::new(own(THREE));
    e.record(true).unwrap();
    e.put_cursor(0, 0);
    e.caption("Figure", "New", false).unwrap();
    e.go(Place { paragraph: 4, at: 0 }, false);
    e.go(Place { paragraph: 5, at: 0 }, true);
    e.erase(false, false).unwrap();
    assert_eq!(told(&e.document), ["Figure 1. New", "Figure 2. One", "Figure 3. Two", "Table 1. All", "See 3 of them."]);
    e.settle_all(false).unwrap();
    assert_eq!((told(&e.document), e.document.differs(&{ let mut document = own(THREE); document.recording = true; document })), (was, None), "{}", writing::piece(&e.document));
}

/// The numbers are right after any steps, and as they were after steps back; a file written of them has the same.
#[test]
fn numbers_are_right_after_any_step() {
    let mut met = 0;
    for seed in 1..=random::rounds(250) {
        let mut document = random::any(seed * 3 + 1);
        random::captioned(&mut random::Dice(seed | 1), &mut document);
        let mut dice = random::Dice(seed * 977 | 1);
        let (mut e, mut clip) = (Editor::new(document), None);
        let right = |e: &Editor, what: &str| { let mut other = e.document.clone(); assert!(series::renumbered(&mut other).is_none(), "seed {seed}: {what}"); };
        let was = told(&e.document);
        met += was.len();
        for _ in 0..12 { let what = crate::acts::acts(&mut dice, &mut e, &mut clip); right(&e, what); }
        while e.undo(false) { right(&e, "back"); }
        assert_eq!(told(&e.document), was, "seed {seed}");
    }
    assert!(met > 250 || random::rounds(250) < 250, "{met}");
}

#[test]
fn a_caption_stays_with_what_it_is_of() {
    // What each is of, and whether that stands before it.
    let of = |text: &str| { let document = own(text); (0..document.paragraphs.len()).filter(|&nth| document.paragraphs[nth].kind == Kind::Caption).map(|nth| series::of(&document, nth)).collect::<Vec<_>>() };
    let (picture, table) = ("![a](a.png)\n\n", "| a |\n| --- |\n| b |\n\n");
    let caption = "{.caption}\nx\n\n";
    assert_eq!(of(THREE), [Some((Of::Picture, true)), Some((Of::Picture, true)), Some((Of::Table, false))]);
    assert_eq!(of(&[caption, picture, caption, picture].concat()), [Some((Of::Picture, false)), Some((Of::Picture, false))]);
    assert_eq!(of(&[picture, caption, table, caption].concat()), [Some((Of::Picture, true)), Some((Of::Table, true))]);
    assert_eq!(of(&["a\n\n", caption, "b\n"].concat()), [None]);
    // On the pages, however much stands before them, they are on one page.
    let most = 60;
    let (mut turns, mut last) = (0, 0);
    for count in 20..most {
        let text = format!("{FRONT}{}{}{}a\n", "Line.\n\n".repeat(count), if count % 2 == 0 { picture } else { caption }, if count % 2 == 0 { caption } else { table });
        let mut s = pages(&text);
        said(&mut s);
        while s.works().is_some() {}
        let count_of = s.desk.as_ref().unwrap().main.count();
        let mut on = vec![Vec::new(); s.editor.document.paragraphs.len()];
        for page in 0..count_of { for spot in s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(page, set).unwrap().spots.iter().map(|spot| spot.paragraph).collect::<Vec<_>>()) { on[spot].push(page); } }
        assert_eq!(on[count].last(), on[count + 1].first(), "{count}: {on:?}");
        if on[count][0] != last { turns += 1; last = on[count][0]; }
    }
    assert!(turns >= 1);
}

/// Files of Word and LibreOffice: the same document comes back, and only what was changed is written anew, but for the numbers.
#[test]
fn files_have_the_numbers() {
    for format in BOTH {
        let (file, left) = made(&own(THREE), format);
        assert!(left.iter().all(|what| what.contains("picture")), "{left:?}");
        let text = body(&file);
        match format {
            Format::Docx => assert!(text.contains("<w:instrText xml:space=\"preserve\"> SEQ Figure \\* ARABIC </w:instrText>") && text.contains("<w:t>2</w:t>") && text.contains("<w:pStyle w:val=\"Caption\"/>"), "{text}"),
            _ => assert!(text.contains("text:name=\"Figure\" text:formula=\"ooow:Figure+1\" style:num-format=\"1\">2</text:sequence>") && text.contains("<text:sequence-decl text:display-outline-level=\"0\" text:name=\"Table\"/>") && text.contains("xmlns:ooow=") && text.contains("text:style-name=\"Caption\""), "{text}"),
        }
        let document = read(&file);
        assert_eq!(told(&document), ["Figure 1. One", "Figure 2. Two", "Table 1. All", "See 3 of them."]);
        assert_eq!(document.paragraphs.iter().filter(|p| p.kind == Kind::Caption).count(), 3);
        // Nothing done: the same text. One taken out: the others are as they were but for their digits.
        assert_eq!(body(&made(&document, format).0), text);
        let mut e = Editor::new(document.clone());
        let nth = document.paragraphs.iter().position(|p| p.kind == Kind::Caption).unwrap();
        e.go(Place { paragraph: nth, at: 0 }, false);
        e.go(Place { paragraph: nth + 1, at: 0 }, true);
        e.erase(false, false).unwrap();
        let now = body(&made(&e.document, format).0);
        let two = if format == Format::Docx { "<w:t>2</w:t>" } else { ">2</text:sequence>" };
        let line = |text: &str, words: &str| { let at = text.find(words).unwrap(); let from = text[..at].rfind(if format == Format::Docx { "<w:p>" } else { "<text:p " }).unwrap(); text[from..at].to_string() };
        assert_eq!(line(&now, "Two"), line(&text, "Two").replace(two, &two.replace('2', "1")));
        // Digits that the file has wrong are right here, and in the file once something else is changed.
        let stale = read(&with(&file, &|text| text.replace(two, &two.replace('2', "17"))));
        assert_eq!(told(&stale), told(&document));
        assert!(files::told(&stale, None).contains("captions that have other numbers there"), "{}", files::told(&stale, None));
        assert!(!files::told(&document, None).contains("captions"), "{}", files::told(&document, None));
        let mut e = Editor::new(stale);
        e.put_cursor(e.document.paragraphs.len() - 1, 0);
        typed_in(&mut e, "x");
        let now = body(&made(&e.document, format).0);
        assert!(now.contains(two) && !now.contains(&two.replace('2', "17")), "{now}");
    }
}
fn typed_in(e: &mut Editor, text: &str) { for c in text.chars() { e.typed(c).unwrap(); } }

/// A series that is counted otherwise there stays as the file has it, all of it; so do new ones of it, which are told of.
#[test]
fn other_counts_stay_as_they_are() {
    let (docx, odt) = (made(&own(THREE), Format::Docx).0, made(&own(THREE), Format::Odt).0);
    let kept = |document: &Document| document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter(|run| matches!(document.get(run.look.object), Some(Thing::Kept(kept)) if kept.what == "field")).count();
    let once = |text: String, from: &str, to: &str| { assert!(text.contains(from), "{text}"); text.replacen(from, to, 1) };
    let boxed = "<w:p><w:r><w:pict><v:shape xmlns:v=\"urn:schemas-microsoft-com:vml\"><v:textbox><w:txbxContent><w:p><w:fldSimple w:instr=\" SEQ Figure \\* ARABIC \"><w:r><w:t>4</w:t></w:r></w:fldSimple></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p><w:sectPr";
    for (file, from, to) in [
        (&docx, "SEQ Figure \\* ARABIC", "SEQ Figure \\* ROMAN"), (&docx, "SEQ Figure \\* ARABIC", "SEQ Figure \\r 5"), (&docx, "SEQ Figure \\* ARABIC", "SEQ figure \\* ARABIC"), (&docx, "<w:sectPr", boxed),
        (&odt, "ooow:Figure+1", "ooow:Figure+2"), (&odt, "style:num-format=\"1\"", "style:num-format=\"i\""),
    ] {
        let format = if from.contains("ooow") || from.contains("style:") { Format::Odt } else { Format::Docx };
        let document = read(&with(file, &|text| once(text, from, to)));
        assert_eq!(told(&document), ["Table 1. All"], "{to}");
        assert!(kept(&document) == 3, "{to}: {}", kept(&document));
        let text = document.source.text.clone();
        let mut e = Editor::new(document);
        let nth = e.document.paragraphs.iter().position(|p| p.kind == Kind::Caption).unwrap();
        e.put_cursor(nth - 1, 0);
        e.caption("Figure", "New", true).unwrap();
        let (file, left) = made(&e.document, format);
        assert!(left.iter().any(|what| what.contains("captions whose numbers another program")), "{to}: {left:?}");
        let now = body(&file);
        assert_eq!(now.matches(if format == Format::Docx { "SEQ " } else { "<text:sequence " }).count(), text.matches(if format == Format::Docx { "SEQ " } else { "<text:sequence " }).count() + 1);
        assert_eq!(told(&read(&file)), ["Table 1. All"], "{to}");
    }
    // Fields as others write them.
    for (field, own) in [("<w:fldSimple w:instr=\" SEQ Plate \\* ARABIC \"><w:r><w:rPr><w:b/></w:rPr><w:t>7</w:t></w:r></w:fldSimple>", true), ("<w:fldSimple w:instr=\"seq Plate\"><w:r><w:t>7</w:t></w:r></w:fldSimple>", true), ("<w:fldSimple w:instr=\"SEQ Plate \\* MERGEFORMAT\"><w:r><w:t>1</w:t></w:r><w:r><w:t>7</w:t></w:r></w:fldSimple>", true), ("<w:fldSimple w:instr=\"SEQ &quot;Plate&quot; \\*ARABIC\"><w:r><w:t>7</w:t></w:r></w:fldSimple>", true), ("<w:fldSimple w:instr=\"SEQ Plate \\n \\h\"/>", false), ("<w:fldSimple w:instr=\"SEQ Plate \\c\"><w:r><w:t>7</w:t></w:r></w:fldSimple>", false)] {
        let document = read(&with(&docx, &|text| once(text, "<w:sectPr", &format!("<w:p><w:r><w:t xml:space=\"preserve\">Plate </w:t></w:r>{field}</w:p><w:sectPr"))));
        assert_eq!(told(&document).last().map(String::as_str), Some(if own { "Plate 1" } else { "See 3 of them." }), "{field}");
    }
}

/// In notes, heads and feet of such files the numbers are digits. What the text refers to is told of once its number is another one.
#[test]
fn what_names_a_caption_is_told_of() {
    for format in BOTH {
        let (file, _) = made(&own("{.caption}\nA [#]{.number of=\"A\"}\n\nb[^n]\n\n[^n]:\n    see [#]{.number of=\"A\"}\n"), format);
        let document = read(&file);
        assert!(told(&document) == ["A 1"] && document.paragraphs.iter().any(|p| p.text() == "see 1"), "{:?}", random::all(&document));
        let (file, _) = made(&own(THREE), format);
        let named = with(&file, &|text| if format == Format::Docx {
            let at = text.find(" SEQ Figure").unwrap();
            let from = text[..at].rfind("<w:p>").unwrap();
            let from = from + text[from..].find("</w:pPr>").unwrap() + 8;
            let to = at + text[at..].find("</w:p>").unwrap();
            [&text[..from], "<w:bookmarkStart w:id=\"7\" w:name=\"_Ref1\"/>", &text[from..to], "<w:bookmarkEnd w:id=\"7\"/>", &text[to..text.find("<w:sectPr").unwrap()], "<w:p><w:r><w:t xml:space=\"preserve\">See </w:t></w:r><w:fldSimple w:instr=\" REF _Ref1 \\p \\h \"><w:r><w:t>Figure 1</w:t></w:r></w:fldSimple></w:p>", &text[text.find("<w:sectPr").unwrap()..]].concat()
        } else {
            let at = text.find("text:ref-name=\"").unwrap() + 15;
            let name = &text[at..at + text[at..].find('"').unwrap()];
            text.replacen("</office:text>", &format!("<text:p>See <text:sequence-ref text:reference-format=\"number\" text:ref-name=\"{name}\">1</text:sequence-ref></text:p></office:text>"), 1)
        });
        let document = read(&named);
        assert_eq!(told(&document).len(), 4);
        let last = document.paragraphs.len() - 1;
        for (before, wanted) in [(false, false), (true, true)] {
            let mut e = Editor::new(document.clone());
            if before { e.put_cursor(0, 0); e.caption("Figure", "New", true).unwrap(); } else { e.put_cursor(last, 0); typed_in(&mut e, "x"); }
            let (_, left) = made(&e.document, format);
            assert_eq!(left.iter().any(|what| what.contains("refers to them")), wanted, "{format:?} {left:?}");
        }
    }
}

#[test]
fn web_pages_have_captions() {
    let page = hypertext::page(&own(THREE), "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
    assert!(page.contains("<p class=\"caption\">Figure <span data-number=\"Figure\">2</span>. Two</p>"), "{page}");
    let again = web::read(&page).unwrap();
    assert_eq!((told(&again), again.paragraphs.iter().filter(|p| p.kind == Kind::Caption).count()), (told(&own(THREE)), 3));
    // Those of others are captions too, with the numbers they have as words.
    let document = web::read("<figure><img src=a.png><figcaption>Figure 1. a</figcaption></figure><table border=1><caption>Table 1</caption><tr><td>a<td>b</table><p class=caption>c").unwrap();
    let kinds: Vec<(Kind, &str)> = document.paragraphs.iter().filter(|p| p.kind == Kind::Caption).map(|p| (p.kind, p.text())).collect();
    assert_eq!(kinds, [(Kind::Caption, "Figure 1. a"), (Kind::Caption, "Table 1"), (Kind::Caption, "c")]);
}

/// `MIND_FILES` names a list of files: the numbers of their captions here, beside those the file shows, and what is not counted.
#[test]
#[ignore]
fn numbers_of_files() {
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        let Ok((document, _)) = files::read(&std::fs::read(path).unwrap()) else { continue };
        let text = &document.source.text;
        let there = if document.source.format == Format::Odt { odt::captions::all(text, 0..text.len()) } else { docx::captions::there(text, 0..text.len()) };
        let digits = |range: std::ops::Range<usize>| text[range].split(['<', '>']).filter(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())).collect::<String>();
        let shows: Vec<String> = there.iter().filter(|nth| nth.told && !nth.gone).map(|nth| format!("{} {}", nth.name, digits(nth.shows.clone()))).collect();
        let here: Vec<String> = document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter_map(|run| match document.get(run.look.object) { Some(Thing::Nth { of, is }) if !document.gone(run.look.change) => Some(format!("{of} {is}")), _ => None }).collect();
        println!("{} captions {}, numbers {} of {}{}", path.rsplit('/').next().unwrap(), document.paragraphs.iter().filter(|p| p.kind == Kind::Caption).count(), here.len(), there.len(), if here.is_empty() { String::new() } else if here == shows { ": as they were".into() } else { format!("\n  HERE  {}\n  THERE {}", here.join(", "), shows.join(", ")) });
    }
}
/// Files with captions for other programs: `MIND_TO` names the directory.
#[test]
#[ignore]
fn made_for_others() {
    let to = std::env::var("MIND_TO").unwrap();
    let mut s = Screen::new(own(&format!("# Captions\n\n{}", THREE.replace("![b](b.png)", "Between.").replace("All", "All of *them*"))));
    s.editor.put_cursor(1, 0);
    s.editor.caption("Рисунок", "Ещё один", true).unwrap();
    for (format, end) in BOTH.into_iter().zip(["docx", "odt"]) { std::fs::write(format!("{to}/captions.{end}"), made(&s.editor.document, format).0).unwrap(); }
    for seed in 0..random::rounds(60) { let document = random::any(seed * 3 + 1); for (format, end) in BOTH.into_iter().zip(["docx", "odt"]) { std::fs::write(format!("{to}/{seed:04}.{end}"), made(&document, format).0).unwrap(); } }
}
