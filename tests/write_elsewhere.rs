//! A document saved in another directory (000-APP-0387), for tests/write_screen_host.rs: its links and the pictures beside it lead
//! where they led, and nothing else of its file changes.
use super::*;
use crate::elsewhere::led;
use crate::pictured::{at, copied, on_disk, part, pasted, puts, saved, stored, turned_to, words};
use crate::pictures::parent;

/// Where all that a document leads to is, from the root.
fn targets(document: &Document, path: &str) -> Vec<String> {
    let dir = parent(path);
    // Where the text itself leads for a picture beside it.
    let format = if path.ends_with(".md") { Format::Markdown } else { Format::Odt };
    document.paragraphs.iter().flat_map(|p| &p.rich.runs).flat_map(|run| [run.look.link, run.look.object]).filter_map(|id| match document.get(id) { Some(Thing::Link { to, .. }) => Some(to.as_str()), Some(Thing::Image { from, .. }) if document.source.picture(from, 1).is_none() => Some(document.source.put(from, format)), _ => None }).map(|to| {
        let (file, tail) = to.split_at(to.find(['#', '?']).unwrap_or(to.len()));
        if crate::office::whole(file) || file.starts_with("www.") { return to.into(); }
        format!("{}{tail}", crate::path::resolve(dir, file))
    }).collect()
}
fn addresses(document: &Document) -> Vec<String> { let mut all: Vec<String> = document.paragraphs.iter().flat_map(|p| &p.rich.runs).flat_map(|run| [run.look.link, run.look.object]).filter_map(|id| match document.get(id) { Some(Thing::Link { to, .. }) => Some(to.clone()), Some(Thing::Image { from, .. }) => Some(from.clone()), _ => None }).collect(); all.dedup(); all }
fn text(path: &str) -> String { String::from_utf8(on_disk(path, usize::MAX).unwrap()).unwrap() }

#[test]
fn an_address_leads_from_elsewhere() {
    for (address, was, dir, there) in [
        ("b.md", "docs", "docs", "b.md"), ("b.md", "docs", "out", "../docs/b.md"), ("./b.md", "docs", "docs/deep", "../b.md"), ("../b.md#part", "docs/deep", "", "docs/b.md#part"), ("b.md?a=../c", "docs", "", "docs/b.md?a=../c"),
        ("#part", "docs", "", "#part"), ("?a", "docs", "", "?a"), ("", "docs", "", ""), ("https://example.org/a", "docs", "", "https://example.org/a"), ("mailto:a@example.org", "docs", "", "mailto:a@example.org"), ("tel:12", "docs", "", "tel:12"),
        ("www.example.org/a", "docs", "", "www.example.org/a"), ("/data/b.md", "docs", "", "/data/b.md"), ("notes/", "docs", "out", "../docs/notes/"), ("..\\b.docx", "docs/deep", "docs", "b.docx"), ("\\\\pc\\b.docx", "docs", "", "\\\\pc\\b.docx"),
        ("../../../b.md", "docs", "out", "../../../b.md"), ("b.md", "ram:docs", "data", "ram:docs/b.md"), ("b.md", "data", "ram:docs", "/data/b.md"), ("my%20b.md", "docs", "out", "../docs/my%20b.md"),
    ] { assert_eq!(led(address, was, dir), there, "{address} from {was} to {dir}"); }
}

const TEXT: &str = "# Links\n\nA [text](b.md), [its part](sub/c.md#part \"C\"), [one above](../up.md) and [the net](https://example.org/b.md).\n\n*\tA list with [here](#links)\n*\tand [a name][name] of it\n\nNothing leads elsewhere __here__.\n\n[name]: ./named.md 'Said once'\n";

/// A Markdown text: only what leads elsewhere is written anew, and back where it was it is as it was.
#[test]
fn a_markdown_text_leads_from_elsewhere() {
    puts("ram:docs/a.md", TEXT.as_bytes());
    let mut s = at("ram:docs/a.md");
    let was = targets(&s.editor.document, "ram:docs/a.md");
    assert_eq!(was, ["ram:docs/b.md", "ram:docs/sub/c.md#part", "ram:up.md", "https://example.org/b.md", "#links", "ram:docs/named.md"]);
    stored(&mut s, "ram:out/deep/a.md");
    let there = "# Links\n\nA [text](../../docs/b.md), [its part](../../docs/sub/c.md#part \"C\"), [one above](../../up.md) and [the net](https://example.org/b.md).\n\n*\tA list with [here](#links)\n*\tand [a name](../../docs/named.md \"Said once\") of it\n\nNothing leads elsewhere __here__.\n\n[name]: ../../docs/named.md \"Said once\"\n";
    // A list that is written anew has signs of its own.
    assert_eq!(text("ram:out/deep/a.md").replace("- A", "*\tA").replace("- and", "*\tand").replace("* A", "*\tA").replace("* and", "*\tand"), there);
    // The document leads from there itself now, and nothing of that is to be undone.
    assert_eq!((targets(&s.editor.document, "ram:out/deep/a.md"), addresses(&s.editor.document)[0].as_str()), (was.clone(), "../../docs/b.md"));
    assert!(!s.status().contains("CHANGED") && s.status().contains("UNDO=0/0"), "{}", s.status());
    let first = text("ram:out/deep/a.md");
    typed(&mut s, "x"); s.key(letter('u', MOD_CTRL));
    stored(&mut s, "ram:out/deep/a.md");
    assert_eq!(text("ram:out/deep/a.md"), first);
    // Further away, and back.
    stored(&mut s, "sd:a.md");
    assert!(text("sd:a.md").contains("A [text](ram:docs/b.md)"), "{}", text("sd:a.md"));
    stored(&mut s, "ram:docs/again.md");
    assert_eq!(text("ram:docs/again.md"), TEXT);
}

/// An office file: nothing of it changes but the addresses, and what was not understood leads along.
#[test]
fn an_office_file_leads_from_elsewhere() {
    puts("ram:docs/a.md", TEXT.as_bytes());
    let was = targets(&at("ram:docs/a.md").editor.document, "ram:docs/a.md");
    for (end, main, href) in [("docx", "word/_rels/document.xml.rels", "Target=\""), ("odt", "content.xml", "xlink:href=\"../")] {
        let (first, there, back) = (format!("ram:docs/a.{end}"), format!("ram:out/deep/a.{end}"), format!("ram:docs/back.{end}"));
        // Made in another directory than the text is in, and then here.
        let mut s = at("ram:docs/a.md");
        stored(&mut s, &format!("ram:made.{end}"));
        turned_to(&mut s, &format!("ram:made.{end}"));
        assert_eq!(targets(&s.editor.document, "ram:made"), was, "{end}");
        stored(&mut s, &first);
        turned_to(&mut s, &first);
        assert_eq!((targets(&s.editor.document, &first), addresses(&s.editor.document)[0].as_str()), (was.clone(), "b.md"), "{end}");
        stored(&mut s, &there);
        let files = [&first, &there].map(|path| on_disk(path, usize::MAX).unwrap());
        let [here, moved] = [0, 1].map(|at| words(&files[at], main));
        assert_eq!(moved, here.replace(&format!("{href}b.md"), &format!("{href}../../docs/b.md")).replace(&format!("{href}sub/"), &format!("{href}../../docs/sub/")).replace(&format!("{href}../up"), &format!("{href}../../up")).replace(&format!("{href}named"), &format!("{href}../../docs/named")), "{end}");
        if end == "docx" { assert_eq!(part(&files[0], "word/document.xml"), part(&files[1], "word/document.xml")); }
        // What is read there leads where it led, and so does the open document, with a paragraph more.
        assert_eq!(targets(&s.editor.document, &there), was, "{end}");
        s.key(key(KEY_END, MOD_CTRL)); press(&mut s, KEY_ENTER); typed(&mut s, "More");
        stored(&mut s, &there);
        let mut other = at(&there);
        assert_eq!(targets(&other.editor.document, &there), was, "{end}");
        stored(&mut other, &back);
        stored(&mut s, &format!("ram:docs/own.{end}"));
        for path in [back, format!("ram:docs/own.{end}")] {
            assert_eq!(words(&on_disk(&path, usize::MAX).unwrap(), main).matches("../../").count(), usize::from(end == "odt"), "{end}");
            assert_eq!(targets(&at(&path).editor.document, &path), was, "{end}");
        }
        // Copies lead from where they are, and the document stays.
        let mut s = at(&first);
        s.root = "ram:".into();
        assert!(String::from_utf8(saved(&mut s, "ram:out/a.html")).unwrap().contains("<a href=\"../docs/b.md\">"), "{end}");
        assert_eq!((s.file.path.as_str(), addresses(&s.editor.document)[0].as_str()), (first.as_str(), "b.md"));
    }
}

/// Pictures that stay beside an office file, and those of a text whose files are gone.
#[test]
fn pictures_beside_a_file_lead_from_elsewhere() {
    for end in ["docx", "odt"] {
        puts("ram:docs/p.md", b"One ![gone](gone.png) and ![far](https://example.org/p.png).\n");
        let path = format!("ram:docs/p.{end}");
        let mut s = at("ram:docs/p.md");
        stored(&mut s, &path);
        assert!(s.status().ends_with("1 picture left beside it"), "{}", s.status());
        turned_to(&mut s, &path);
        assert_eq!(addresses(&s.editor.document), ["gone.png", "https://example.org/p.png"], "{end}");
        stored(&mut s, &format!("ram:p.{end}"));
        assert_eq!(addresses(&s.editor.document), ["docs/gone.png", "https://example.org/p.png"], "{end}");
        assert_eq!(addresses(&at(&format!("ram:p.{end}")).editor.document), ["docs/gone.png", "https://example.org/p.png"], "{end}");
        // The picture is there again: it is shown, and stays beside the file, which leads to it.
        puts("ram:docs/gone.png", CAT);
        assert_eq!(s.picture("docs/gone.png", usize::MAX).as_deref(), Some(CAT), "{end}");
        typed(&mut s, "x");
        stored(&mut s, &format!("ram:q/p.{end}"));
        assert_eq!((addresses(&s.editor.document)[0].as_str(), s.picture("../docs/gone.png", usize::MAX).as_deref()), ("../docs/gone.png", Some(CAT)), "{end}");
        assert_eq!(addresses(&at(&format!("ram:q/p.{end}")).editor.document)[0], "../docs/gone.png", "{end}");
        super::pictured::gone("ram:docs/gone.png");
    }
}

/// The pages show the pictures beside a text from its new directory too, and those of a new text from its first one.
#[test]
fn pages_show_what_is_beside_a_file_saved_elsewhere() {
    let (cat, seen) = (Some((40, 24)), |s: &Screen| { let shown = s.desk.as_ref().unwrap().shelf.sizes(&s.editor.document); addresses(&s.editor.document).iter().map(|from| shown(from)).collect::<Vec<_>>() });
    puts("ram:t/pics/cat.png", CAT);
    puts("ram:t/a.md", b"![cat](pics/cat.png)\n");
    let mut s = at("ram:t/a.md");
    (s.canvas, s.window) = (true, true);
    sheets(&mut s, 120, 40);
    assert_eq!(seen(&s), [cat]);
    for path in ["ram:t/out/deep/a.md", "ram:a.md", "ram:t/b.md"] {
        stored(&mut s, path);
        draw(&mut s, 120, 40);
        assert_eq!(seen(&s), [cat], "{path}");
    }
    let new = || { let mut s = open("![cat](pics/cat.png)\n"); s.file.path = String::new(); (s.load, s.root) = (on_disk, "ram:".into()); s };
    for path in ["ram:t/new.odt", "ram:t/new.docx"] {
        stored(&mut new(), path);
        assert_eq!(addresses(&at(path).editor.document), ["pics/cat.png"], "{path}");
    }
    let mut s = new();
    (s.canvas, s.window) = (true, true);
    sheets(&mut s, 120, 40);
    assert_eq!(seen(&s), [None]);
    stored(&mut s, "ram:t/new.md");
    draw(&mut s, 120, 40);
    assert_eq!((seen(&s), addresses(&s.editor.document), text("ram:t/new.md").as_str()), (vec![cat], vec![String::from("pics/cat.png")], "![cat](pics/cat.png)\n"));
    // One that is there already is led to.
    puts("pics/cat.png", CAT);
    let mut s = new();
    stored(&mut s, "ram:t/new.md");
    assert_eq!(text("ram:t/new.md"), "![cat](/pics/cat.png)\n");
    super::pictured::gone("pics/cat.png");
}

/// What was copied leads from where the document is saved then.
#[test]
fn a_copy_leads_from_elsewhere() {
    puts("ram:docs/a.md", b"A [text](b.md)\n");
    let mut s = at("ram:docs/a.md");
    copied(&mut s);
    stored(&mut s, "ram:a.md");
    pasted(&mut s);
    stored(&mut s, "ram:a.md");
    assert_eq!(targets(&s.editor.document, "ram:a.md"), ["ram:docs/b.md"; 2]);
    assert_eq!(targets(&at("ram:a.md").editor.document, "ram:a.md"), ["ram:docs/b.md"; 2]);
    // A new document has no place before it is saved: what is typed there is meant for that one.
    let mut s = Screen::new(Document::default());
    (s.load, s.root) = (on_disk, "ram:".into());
    typed(&mut s, "word");
    s.key(key(KEY_HOME, MOD_SHIFT)); s.key(letter('k', MOD_CTRL));
    for _ in 0..40 { s.key(key(KEY_BACKSPACE, 0)); }
    typed(&mut s, "b.md"); press(&mut s, KEY_ENTER);
    stored(&mut s, "ram:new/one.md");
    assert_eq!(text("ram:new/one.md"), "[word](b.md)\n");
    stored(&mut s, "ram:one.md");
    assert_eq!(text("ram:one.md"), "[word](new/b.md)\n");
}

/// Any document, saved again and again in any directories as any kind of file, leads where it led.
#[test]
fn any_document_leads_where_it_led() {
    const DIRS: [&str; 6] = ["ram:", "ram:docs/", "ram:docs/deep/", "ram:other/", "ram:docs/deep/er/", "ram:docs/"];
    for seed in 1..=super::random::rounds(300) {
        let mut dice = super::random::Dice(seed * 7919 + 3);
        let mut to = || -> String { let file = ["b.md", "../b.md", "sub/c.docx#part", "./d.odt", "#here", "https://example.org/", "../../deep/e.md?f=../g", "my%20file.md", "../deep/", "f.md 'said'"][dice.roll(10)]; file.into() };
        let mut lines: Vec<String> = (0..3).map(|nth| format!("Line {nth} with [a link]({}) and [another one]({}) in it.", to(), to())).collect();
        lines.push(format!("- An item\n- with [one]({})\n\n> and ![gone]({}) there[^1]\n\n[^1]: A note with [one]({}).", to(), to(), to()));
        // Deep enough for all of them to lead somewhere.
        let mut path = format!("{}a.md", DIRS[[2, 4][dice.roll(2)]]);
        puts(&path, lines.join("\n\n").as_bytes());
        let mut s = at(&path);
        let was = targets(&s.editor.document, &path);
        for step in 0..6 {
            if dice.roll(3) == 0 { s.key(key(if dice.roll(2) == 0 { KEY_HOME } else { KEY_END }, MOD_CTRL)); typed(&mut s, "x"); }
            if dice.roll(4) == 0 { s.key(letter('u', MOD_CTRL)); }
            path = format!("{}a{step}{}", DIRS[dice.roll(6)], [".md", ".docx", ".odt"][dice.roll(3)]);
            stored(&mut s, &path);
            let sorted = |mut all: Vec<String>| { all.retain(|to| !to.is_empty()); all.sort(); all };
            // A file that lacks something is a copy: the document stays with its own.
            assert_eq!(sorted(targets(&s.editor.document, &s.file.path)), sorted(was.clone()), "seed {seed} step {step} {} {path}", s.file.path);
            let mut other = at(&path);
            assert_eq!(sorted(targets(&other.editor.document, &path)), sorted(was.clone()), "seed {seed} step {step} read from {path}");
            if dice.roll(2) == 0 { core::mem::swap(&mut s, &mut other); }
        }
    }
}

/// Real files, by MIND_FILES: each opened in one directory and saved in another as its own kind and as the others leads where it led;
/// saved back it is as it was. What is not so is told.
#[test]
#[ignore]
fn files_lead_where_they_led() {
    let (mut all, mut leading, mut good, mut back) = (0, 0, 0, [0; 2]);
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        let end = [".docx", ".odt"].into_iter().find(|end| path.ends_with(end)).unwrap_or(".md");
        let Ok(bytes) = std::fs::read(path) else { continue };
        let from = format!("ram:docs/deep/in{end}");
        if files::read(&bytes).is_err() { continue; }
        puts(&from, &bytes);
        let mut s = at(&from);
        // Pictures only of Markdown texts, whose own are beside them, and no matter how signs in an address are said.
        let sorted = |s: &Screen, path: &str| -> Vec<String> {
            let mut document = s.editor.document.clone();
            if end != ".md" { for paragraph in &mut document.paragraphs { for run in &mut paragraph.rich.runs { run.look.object = 0; } } }
            let mut all: Vec<String> = targets(&document, path).into_iter().filter(|to| !to.is_empty()).map(|to| ["%20", " ", "%22", "\"", "%23", "#", "%25", "%"].chunks(2).fold(to, |to, two| to.replace(two[0], two[1]))).collect();
            all.sort(); all.dedup();
            all
        };
        let was = sorted(&s, &from);
        all += 1;
        if was.iter().any(|to| to.starts_with("ram:")) { leading += 1; }
        let mut right = true;
        for kind in [end, ".md", ".docx", ".odt"] {
            let there = format!("ram:other/out{kind}");
            stored(&mut s, &there);
            let now = sorted(&at(&there), &there);
            if now != was { right = false; println!("{path} as {kind}: gone {:?}, new {:?}", was.iter().filter(|to| !now.contains(to)).take(3).collect::<Vec<_>>(), now.iter().filter(|to| !was.contains(to)).take(3).collect::<Vec<_>>()); }
            if kind == end && kind == ".md" {
                let mut s = at(&there);
                stored(&mut s, "ram:docs/deep/back.md");
                back[1] += 1;
                if on_disk("ram:docs/deep/back.md", usize::MAX).unwrap() == bytes { back[0] += 1; } else { println!("{path}: not as it was"); if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{}", path.replace('/', "_")), on_disk("ram:docs/deep/back.md", usize::MAX).unwrap()).unwrap(); } }
            }
            s = at(&from);
        }
        good += right as usize;
    }
    println!("{all} files, {leading} with addresses beside them, {good} lead where they led; {} of {} saved back are as they were", back[0], back[1]);
}
