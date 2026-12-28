//! Host tests of `mind::xml`, the bounded reader of XML (266-APP-0275): tags, attributes, texts and references, what is
//! passed over, a document read from a place in it, and documents that are not well formed, mutated ones among them.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/xml_host.rs -o <out> && <out>
extern crate alloc;
#[path = "../libmind/src/xml.rs"]
mod xml;

use xml::{declared, local, unescape, Event, Reader, PIECE};

// The events of a document as text: <a k="v"> starts, </a> ends, <a/> an empty one, and texts as they are.
fn read(document: &str) -> (String, usize) {
    let (mut reader, mut out) = (Reader::new(document.as_bytes()), String::new());
    let name = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => {
                out += &format!("<{}", name(tag.name));
                for (key, value) in tag.attributes() { out += &format!(" {}=[{}]", name(key), name(value)); }
                out += if tag.empty { "/>" } else { ">" };
            }
            Event::End(tag) => out += &format!("</{}>", name(tag)),
            Event::Text(text) => { let mut plain = String::new(); unescape(&name(text), &mut plain); out += &plain; }
            Event::Data(text) => out += &format!("[{}]", name(text)),
        }
    }
    (out, reader.damaged)
}

#[test]
fn a_document_is_read() {
    let document = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- a <b> --><book xmlns:l='http://x/y' lang=\"ru\"><p id = 'one' >Том &amp; Анна &#8212; &#x2014;&nbsp;1 &lt; 2</p><image l:href=\"#a.png\"/><br /></book>";
    let (events, damaged) = read(document);
    assert_eq!(events, "\n<book xmlns:l=[http://x/y] lang=[ru]><p id=[one]>Том & Анна — —\u{A0}1 < 2</p><image l:href=[#a.png]/><br/></book>");
    assert_eq!(damaged, 0);
    assert_eq!(declared(document.as_bytes()), Some("utf-8"));
    assert_eq!(declared(b"\xEF\xBB\xBF<?xml version='1.0' encoding='windows-1251' ?><a/>"), Some("windows-1251"));
    assert_eq!((declared(b"<a/>"), declared(b"<?xml version='1.0'?>"), declared(b"<?xml encoding='x'")), (None, None, None));
    assert_eq!((local(b"l:href"), local(b"href"), local(b"a:")), (&b"href"[..], &b"href"[..], &b""[..]));
}

#[test]
fn an_attribute_is_found_whatever_its_prefix() {
    let tag = |text: &'static str| match Reader::new(text.as_bytes()).next() { Some(Event::Start(tag)) => tag, other => panic!("{:?}", other) };
    for text in ["<a l:href='#n1' type=\"note\">", "<a type='note' xlink:href = \"#n1\" >", "<a\n\ttype=note\n\thref=#n1>", "<a lone type='note' href='#n1'/>"] {
        assert_eq!((tag(text).attribute("href"), tag(text).attribute("type")), (Some(&b"#n1"[..]), Some(&b"note"[..])), "{}", text);
    }
    assert_eq!(tag("<a b='1>2'>").attribute("b"), Some(&b"1>2"[..]));
    assert_eq!(tag("<a b=''>").attribute("b"), Some(&b""[..]));
    assert_eq!(tag("<a b='1'>").attribute("c"), None);
}

#[test]
fn a_doctype_is_passed_over_and_declares_nothing() {
    let laughs = "<!DOCTYPE lolz [<!ENTITY lol \"lol>\"><!ENTITY lol2 \"&lol;&lol;\"><!ELEMENT a (#PCDATA)>]><a>&lol2;&lol;</a>";
    assert_eq!(read(laughs), (String::from("<a>&lol2;&lol;</a>"), 0));
    assert_eq!(read("<!DOCTYPE a SYSTEM \"file:///etc/passwd\"><a/>"), (String::from("<a/>"), 0));
    // One without an end costs its first characters, not the book.
    let (events, damaged) = read("<!DOCTYPE a [<a>text</a>");
    assert!(events.ends_with("<a>text</a>") && damaged > 0, "{}", events);
}

#[test]
fn sections_of_data_and_comments() {
    assert_eq!(read("<a><![CDATA[1 < 2 && <b> &amp;]]></a>"), (String::from("<a>[1 < 2 && <b> &amp;]</a>"), 0));
    assert_eq!(read("<a>x<!-- -- > --->y<!----></a>"), (String::from("<a>xy</a>"), 0));
    assert_eq!(read("<a><![CDATA[]]></a>"), (String::from("<a></a>"), 0));
    assert_eq!(read("<a><![CDATA[never").1, 1);
    assert_eq!(read("<a><!-- never").1, 1);
}

#[test]
fn what_is_not_well_formed_is_read_and_counted() {
    for (document, events) in [
        ("<p>a < b</p>", "<p>a < b</p>"),
        ("<p>1<2 & 3</p>", "<p>1<2 & 3</p>"),
        ("<p>R&D &unknown; &#0; &#xD800; &;</p>", "<p>R&D &unknown; \0 \u{FFFD} &;</p>"),
        ("<p class='x <b>bold</b></p>", "<p class=[x ]><b>bold</b></p>"),
        ("<p", "<p>"),
        ("<p>text", "<p>text"),
        ("</p></p>", "</p></p>"),
        ("<", "<"),
        ("", ""),
    ] {
        assert_eq!(read(document).0, events, "{}", document);
    }
    assert_eq!(read("<p>a < b</p>").1, 1);
}

#[test]
fn a_long_text_is_given_in_pieces_that_break_no_character_and_no_reference() {
    let words = "слово и ещё слово &mdash; ".repeat(2000);
    let solid = "ы&amp;".repeat(5000);
    for text in [&words, &solid] {
        let document = format!("<p>{}</p>", text);
        let (mut reader, mut whole, mut pieces) = (Reader::new(document.as_bytes()), String::new(), 0);
        while let Some(event) = reader.next() {
            if let Event::Text(piece) = event {
                assert!(piece.len() <= PIECE && !piece.is_empty());
                assert_eq!(&document.as_bytes()[reader.start..reader.at()], piece);
                unescape(std::str::from_utf8(piece).expect("cut between characters"), &mut whole);
                pieces += 1;
            }
        }
        assert!(pieces >= text.len() / PIECE);
        assert_eq!(whole, text.replace("&mdash;", "—").replace("&amp;", "&"));
    }
}

#[test]
fn a_part_of_a_document_is_read_from_any_event() {
    let document = "<a>one <b k='v'>two</b><![CDATA[three]]> four<c/></a>";
    let (mut reader, mut starts) = (Reader::new(document.as_bytes()), Vec::new());
    let mut all = Vec::new();
    while let Some(event) = reader.next() { starts.push(reader.start); all.push(event); }
    for (i, &from) in starts.iter().enumerate() {
        // The text of a section of data has no beginning of its own.
        if matches!(all[i], Event::Data(_)) { continue; }
        let mut part = Reader::within(document.as_bytes(), from, document.len());
        let rest: Vec<Event> = std::iter::from_fn(|| part.next()).collect();
        assert_eq!(rest, all[i..]);
    }
    assert_eq!(Reader::within(document.as_bytes(), 3, 7).next(), Some(Event::Text(b"one ")));
    assert_eq!(Reader::within(document.as_bytes(), 900, 1000).next(), None);
}

#[test]
fn mutated_documents_end_and_give_what_is_in_them() {
    let document = "<?xml version='1.0'?><!DOCTYPE a [<!ENTITY e 'x'>]><a k='v' l:m=\"n\">Текст &amp; &#1081; <![CDATA[ data ]]><!-- c --><b/><c d='1'>ещё</c></a>".repeat(3);
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move |below: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as usize % below };
    for _ in 0..40_000 {
        let mut bytes = document.as_bytes()[..random(document.len()) + 1].to_vec();
        for _ in 0..random(6) {
            let at = random(bytes.len());
            match random(4) {
                0 => bytes[at] = random(256) as u8,
                1 => bytes[at] = b"<>&;'\"/![]=-?"[random(13)],
                2 => { bytes.remove(at); if bytes.is_empty() { bytes.push(b'<'); } }
                _ => { let end = (at + random(20)).min(bytes.len()); let part = bytes[at..end].to_vec(); let to = random(bytes.len()); bytes.splice(to..to, part); }
            }
        }
        let (mut reader, mut last, mut events) = (Reader::new(&bytes), 0, 0);
        while let Some(event) = reader.next() {
            assert!(reader.start >= last && reader.at() > reader.start && reader.at() <= bytes.len(), "each event is further on");
            last = reader.at();
            events += 1;
            if let Event::Start(tag) = event { for (name, value) in tag.attributes() { assert!(!name.is_empty() && value.len() <= bytes.len()); } }
        }
        assert!(events <= bytes.len());
        let _ = declared(&bytes);
        unescape(&String::from_utf8_lossy(&bytes), &mut String::new());
    }
}
