//! Mutated input for the parsers of what the network sends (500-ASR-0019): HTML and its links, mail in MIME, IMAP and SMTP,
//! Telegram's and Mastodon's JSON, event streams, cookies, HTTP heads and addresses. Every input must end without a panic,
//! and what the parser hands on keeps the rule its user relies on: no control characters in text for the screen, no
//! path in a file's name, the same answer however the stream was cut. A run is evidence of its inputs, not a proof (MC-12.2).
#![allow(dead_code)]
extern crate alloc;

#[allow(dead_code)]
#[path = "../common/abi.rs"]
pub mod abi;
#[allow(dead_code)]
#[path = "../libmind/src/arch/mod.rs"]
pub mod arch;
#[allow(dead_code)]
#[path = "../libmind/src/sys.rs"]
pub mod sys;
#[allow(dead_code)]
pub mod dev {
    pub fn cap_info(_slot: usize) -> (usize, usize, usize) {
        (0, 0, 0)
    }
}
#[allow(dead_code)]
pub mod mem {
    pub struct Pages(Vec<u8>);
    impl Pages {
        pub fn new(bytes: usize) -> Option<Self> {
            Some(Self(vec![0; bytes]))
        }
        pub fn len(&self) -> usize {
            self.0.len()
        }
        pub fn as_slice(&self) -> &[u8] {
            &self.0
        }
        pub fn as_mut_slice(&mut self) -> &mut [u8] {
            &mut self.0
        }
        pub fn share(&self) -> crate::sys::Result<usize> {
            Err(crate::sys::Error::Rights)
        }
    }
    pub struct Mapping;
    impl Mapping {
        pub fn new(_slot: usize) -> crate::sys::Result<Self> {
            Err(crate::sys::Error::Rights)
        }
        pub fn len(&self) -> usize {
            0
        }
        pub fn as_slice(&self) -> &[u8] {
            &[]
        }
        pub fn as_mut_slice(&mut self) -> &mut [u8] {
            &mut []
        }
    }
}
#[allow(dead_code)]
pub mod ipc {
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Message {
        pub data: [usize; 2],
        pub cap: usize,
        pub moved: bool,
    }
    impl Message {
        pub fn new(a: usize, b: usize) -> Self {
            Self {
                data: [a, b],
                cap: 0,
                moved: false,
            }
        }
        pub fn with_cap(mut self, cap: usize, _rights: u8) -> Self {
            self.cap = cap;
            self
        }
        pub fn with_cap_moved(mut self, cap: usize, _rights: u8) -> Self {
            self.cap = cap;
            self.moved = true;
            self
        }
    }
    #[derive(Clone, Copy, Debug)]
    pub struct Received {
        pub data: [usize; 2],
        pub sender: u64,
        pub badge: u16,
        pub cap_received: bool,
        pub is_call: bool,
        pub irq: Option<usize>,
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Endpoint(pub usize);
    impl Endpoint {
        pub fn call(&self, _m: &Message, _r: usize) -> crate::sys::Result<Received> {
            Err(crate::sys::Error::Peer)
        }
        pub fn call_timeout(&self, _m: &Message, _r: usize, _ms: u32) -> crate::sys::Result<Received> {
            Err(crate::sys::Error::Peer)
        }
    }
    pub fn kind(_slot: usize) -> usize {
        0
    }
    pub fn reply(_m: &Message) -> crate::sys::Result<()> {
        Ok(())
    }
    pub fn save_reply() -> crate::sys::Result<usize> {
        Ok(0)
    }
    pub fn reply_saved(_s: usize, _m: &Message) -> crate::sys::Result<()> {
        Ok(())
    }
    pub fn drop_cap(_s: usize) -> crate::sys::Result<()> {
        Ok(())
    }
    pub fn revoke(_s: usize) -> crate::sys::Result<usize> {
        Ok(0)
    }
}
#[allow(dead_code)]
pub mod idl {
    #[path = "../../libmind/src/idl/codec.rs"]
    pub mod codec;
    #[path = "../../libmind/src/idl/wire.rs"]
    pub mod wire;
    #[path = "../../libmind/src/idl/parse.rs"]
    pub mod parse;
}
#[allow(dead_code)]
#[path = "../libmind/src/mail_session_parse.rs"]
pub mod mail_session_parse;
#[path = "../common/font16.rs"]
pub mod font16;
#[path = "../libmind/src/keys.rs"]
pub mod keys;
#[path = "../libmind/src/util.rs"]
pub mod util;
#[path = "../libmind/src/tui/mod.rs"]
pub mod tui;
#[path = "../libmind/src/sha256.rs"]
pub mod sha256;
#[path = "../libmind/src/html.rs"]
pub mod html;
#[path = "../libmind/src/mime.rs"]
pub mod mime;
#[path = "../libmind/src/mail.rs"]
pub mod mail;
#[path = "../libmind/src/sse.rs"]
pub mod sse;
#[path = "../libmind/src/http.rs"]
pub mod http;
#[path = "../libmind/src/json.rs"]
pub mod json;
#[path = "../libmind/src/multipart.rs"]
pub mod multipart;
#[path = "../libmind/src/telegram.rs"]
pub mod telegram;
#[path = "../libmind/src/mastodon.rs"]
pub mod mastodon;
#[path = "../www/src/cookie.rs"]
pub mod cookie;
#[path = "../www/src/cli.rs"]
pub mod cli;
#[path = "../www/src/view.rs"]
pub mod view;
#[path = "../mail/src/tui.rs"]
pub mod mail_tui;
#[path = "fuzz_inputs.rs"]
mod fuzz_inputs;

use fuzz_inputs::{fuzz, Random};

/// What `html::sanitize_text` promises of text for the screen: no control character but a line feed, no character that turns or
/// hides text.
fn shown(text: &str) {
    for c in text.chars() {
        let n = c as u32;
        assert!(c == '\n' || (n >= 0x20 && !(0x7F..=0x9F).contains(&n)), "a control character {n:#x} in text for the screen");
        assert!(!matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'), "a direction override {n:#x} in text for the screen");
    }
}

/// `bytes` in pieces of the generator's choice.
fn pieces<'a>(bytes: &'a [u8], random: &mut Random) -> Vec<&'a [u8]> {
    let (mut rest, mut out) = (bytes, Vec::new());
    while !rest.is_empty() { let n = (1 + random.below(40)).min(rest.len()); out.push(&rest[..n]); rest = &rest[n..]; }
    out
}

const HTML_WORDS: &[&[u8]] = &[b"<a href=\"", "<a href=\"страница.html\">".as_bytes(), b"<img src=x alt='", b"<script>", b"</script>", b"<style>", b"<table><tr><td>", b"</table>", b"<li>", b"<ul>", b"<ol start=99999999999>",
    b"<pre>", b"<div>", b"</div>", b"<b>", b"</p>", b"<p>", b"<form action=x>", b"<input type=radio name=a>", b"<select><option>", b"<textarea>", b"<svg>", b"<math>", b"<template>", b"<!--", b"-->", b"<!DOCTYPE", b"<![CDATA[", b"&#",
    b"&#x110000;", b"&#xD800;", b"&amp", b"&nbsp;", b"&NotEqualTilde;", "é".as_bytes(), "\u{202E}".as_bytes(), "\u{9B}".as_bytes(), b"\x1b[2J", b"colspan=4294967295", b"<meta http-equiv=refresh content='0;url=", b"<base href='//", b"<frameset>", b"\0"];

/// A page of the largest size made of one piece again and again: each has to be read in about one walk, not one for every piece.
#[test]
fn a_page_of_one_tag_many_times_is_read_in_one_walk() {
    for piece in ["<", "<a href='", "<a href=\"", "<x a='>", "</", "<!--", "<![CDATA[", "<script>x</script ", "&", "<p>"] {
        let page = piece.repeat(256 * 1024 / piece.len());
        let started = std::time::Instant::now();
        let _ = html::render(&page, html::LinkStyle::Inline);
        assert!(started.elapsed().as_secs() < 30, "{piece:?} many times took {} s", started.elapsed().as_secs());
    }
}

fn html_samples() -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = [
        "<!DOCTYPE html><html><head><meta charset=utf-8><title>A page</title><base href=\"https://mind.test/a/\"></head><body><h1>Head</h1><p>One <b>two</b> <a href=\"/x?y=1#z\">three &amp; four</a>.<br>Five<ul><li>six<li>seven</ul>\
         <table><tr><th>a<th>b<tr><td>1<td colspan=2>2</table><img src=\"https://mind.test/i.png\" alt=\"a picture\"><script>alert(1)</script><style>p{}</style></body></html>",
        "<form action=\"find\" method=post><input name=q value='x'><input type=checkbox name=c checked><input type=radio name=r value=1><input type=radio name=r value=2 checked><select name=s><option value=1>one<option selected>two</select>\
         <textarea name=t>text\nmore</textarea><input type=file name=f><button name=go value=1>Go</button></form>",
        "<p>Привет, <a href=\"страница.html\">мир</a> &mdash; <span style=\"display:none\">hidden</span><a href='javascript:alert(1)'>bad</a><a href=\"https://evil.test/\">https://bank.test/</a>",
        "<dl><dt>a<dd>b</dl><blockquote>q<pre>  one\n  two</pre></blockquote><ol start=3 reversed><li value=9>x</ol><ruby>a<rt>b</ruby><details><summary>s</summary>t</details><hr><svg><title>x</title></svg><math><mi>y</mi></math>",
        "<b><i><u>mis</b>nested</u></i><table><b>out<tr><td><table><td>in</table></table><p><p></div></p><template><td>t</template><select><table></select></table>",
    ].iter().map(|s| s.as_bytes().to_vec()).collect();
    // html5lib's own cases (tests/www_html5lib_corpus.txt), each document in hex.
    let corpus = std::fs::read_to_string("tests/www_html5lib_corpus.txt").unwrap();
    for line in corpus.lines().filter(|line| line.starts_with("TREE\t") || line.starts_with("TOK\t")) {
        let columns: Vec<&str> = line.split('\t').collect();
        let hex = columns[if columns[0] == "TREE" { 3 } else { 4 }];
        out.push((0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect());
    }
    out
}

fn bounded(text: &str) { assert!(text.len() <= html::MAX_TEXT_OUT + 64 * 1024, "{} bytes of text", text.len()); }

#[test]
fn html_is_reduced_and_laid_out() {
    let samples = html_samples();
    assert!(samples.len() > 1000, "html5lib's cases are read");
    fuzz("html", 500_0019, 6000, &samples, HTML_WORDS, |input, random| {
        let text = String::from_utf8_lossy(input);
        for style in [html::LinkStyle::Inline, html::LinkStyle::Numbered] {
            let reduced = html::render(&text, style);
            shown(&reduced.text);
            bounded(&reduced.text);
            for link in &reduced.links { shown(&link.href); shown(&link.label); }
        }
        let dom = html::ParsedDom::parse_local(input);
        let _ = (dom.detected_charset(), dom.extract_bookmarks());
        let reduced = html::reduce_dom_to_text(&dom);
        shown(&reduced.text);
        bounded(&reduced.text);
        let width = *random.pick(&[1usize, 2, 20, 80, 240]);
        let page = html::layout_dom(&dom, None, width);
        let _ = html::parse_page_with_forms(&text, Some(&page.forms), width);
        for form in &page.forms {
            for field in &form.fields { let _ = html::field_preview(field); }
            let _ = html::encode_form_urlencoded(&html::collect_form_pairs(form, Some(("go", "1"))));
        }
        for link in &reduced.links { let _ = html::resolve_url("https://mind.test/a/b?c", &link.href); }
        let _ = html::wrap_text_lines(&reduced.text, width);
        true
    });
}

#[test]
fn addresses_and_links_resolve() {
    let samples: Vec<Vec<u8>> = ["https://mind.test/a/b/../c?d=e#f", "../x/./y?z", "//other.test/p", "?q=1", "#top", "mailto:a@mind.test", "file:data/x.html", "страница.html", "/", "HTTP://Mind.Test:8080/%D0%BF", "javascript:alert(1)", "http://[::1]/", "https://user:pw@mind.test/"]
        .iter().map(|s| s.as_bytes().to_vec()).collect();
    fuzz("address", 500_0020, 60_000, &samples, &[b"//", b"..", b"/", b"?", b"#", b":", b"@", b"%", b"\\", b"http://", b"https://", b"file:", "я".as_bytes(), "\u{1F600}".as_bytes(), b"\r\nHost: x", b" ", b"65536", b"[", b"]"], |input, random| {
        let text = String::from_utf8_lossy(input);
        for base in ["https://mind.test/a/b?c", "http://mind.test", "file:data/dir/page.html", "file:ram:x", "", &text] {
            if let Ok(whole) = html::resolve_url(base, &text) {
                if let Ok(url) = http::Url::parse(&whole) {
                    // What is sent in a request's first line and `Host` ends neither.
                    assert!(!url.path.bytes().chain(url.authority.bytes()).any(|b| b <= b' ' || b == 0x7F), "a control character or a space in an accepted address {whole:?}");
                    assert!(url.path.starts_with('/') && !url.host.is_empty() && url.port != 0, "{whole:?}");
                }
            }
        }
        let _ = (http::http_date(&text), cookie::parse_cookie_date(&text), mastodon::normalize_instance_base(&text), mime::is_valid_email_addr(&text));
        for address in mime::parse_address_list(&text) { shown(&address.display()); }
        let _ = random;
        true
    });
}

const MAIL_WORDS: &[&[u8]] = &[b"\r\n", b"\r\n\r\n", b"--b", b"--b--", b"boundary=\"b\"", b"boundary=", b"Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\n", b"Content-Type: message/rfc822\r\n\r\n", b"Content-Transfer-Encoding: base64\r\n", b"quoted-printable",
    b"=?UTF-8?B?0J/RgA==?=", b"=?KOI8-R?Q?=C0?=", b"=?", b"?=", b"filename*0*=UTF-8''%D0", b"filename=\"../../x\"", b"filename*1=", b"charset=utf-16", b"charset=windows-1251", b"format=flowed; delsp=yes", b"> ", b"=\r\n", b"=ZZ", b"(((", b"\"", b"<", b"\\", b"\x1b[31m", "\u{202E}".as_bytes(), b"\0", b":"];

fn mail_samples() -> Vec<Vec<u8>> {
    [
        concat!("From: =?UTF-8?B?0JDQu9C4?= =?UTF-8?B?0YHQsA==?= <alice@mind.test>\r\nTo: \"Bob, Jr.\" <bob@mind.test>, Team: carol@mind.test (Carol);\r\nCc: =?KOI8-R?B?9MXT1A==?= <koi@mind.test>\r\nSubject: =?UTF-8?Q?Status_=F0=9F=9A=80?=\r\n\tcontinued\r\n",
            "Date: Fri, 12 Dec 2026 02:00:00 +0000\r\nMessage-ID: <m@mind.test>\r\nReferences: <r@mind.test> <p@mind.test>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\npreamble\r\n--b\r\nContent-Type: multipart/alternative; boundary=c\r\n\r\n",
            "--c\r\nContent-Type: text/plain; charset=utf-8; format=flowed; delsp=yes\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n> Hello =\r\nthere =D0=9F \r\nmore\r\n-- \r\nme\r\n--c\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: base64\r\n\r\nPHA+SGk8L3A+PGEgaHJlZj0iaHR0cHM6Ly9taW5kLnRlc3QvIj54PC9hPg==\r\n--c--\r\n",
            "--b\r\nContent-Type: application/pdf; name=\"r.pdf\"\r\nContent-Disposition: attachment; filename*0*=UTF-8''%D0%BE%D1%82; filename*1*=%D1%87%D1%91; filename*2=\"t.pdf\"\r\nContent-ID: <x@y>\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0xLjQK\r\nAAECAwQF\r\n--b--\r\nepilogue\r\n"),
        "From: a@mind.test\r\nSubject: plain\r\n\r\nbody\r\n",
        "From: a@mind.test\nContent-Type: message/rfc822\n\nFrom: b@mind.test\nContent-Type: multipart/digest; boundary=x\n\n--x\n\nSubject: in\n\nhi\n--x--\n",
        "Content-Type: text/html; charset=windows-1251\r\nContent-Disposition: inline; filename=\"C:\\\\dir\\\\..\\\\con.txt\"\r\n\r\n<p>\u{cf}<img src=https://mind.test/pixel>",
    ].iter().map(|s| s.as_bytes().to_vec()).collect()
}

fn plain_name(name: &str) {
    shown(name);
    assert!(!name.contains(['/', '\\', ':', '\0', '\n']) && name != ".." && name != "." && !name.is_empty(), "an attachment named {name:?}");
}

#[test]
fn mail_messages_are_parsed() {
    use idl::parse::{MimeEnvelope, MimePartPage};
    let state = std::cell::RefCell::new(session());
    fuzz("mime", 500_0021, 6000, &mail_samples(), MAIL_WORDS, |input, random| {
        let message = mime::parse_message(input);
        for text in [&message.subject, &message.date, &message.message_id, &message.in_reply_to].into_iter().chain(&message.references) { shown(text); }
        shown(&message.body_text);
        if let Some(text) = &message.html_reduced { shown(text); }
        for address in message.from.iter().chain(&message.to).chain(&message.cc).chain(&message.reply_to) { shown(&address.display()); }
        for attachment in &message.attachments { plain_name(&attachment.filename); assert!(attachment.data.len() <= input.len()); }
        // The parser service's session: the same message, in pieces.
        let mut state = state.borrow_mut();
        let parts = pieces(input, random);
        state.mime_reset();
        let mut loaded = parts.is_empty();
        for (i, piece) in parts.iter().enumerate() { loaded = state.mime_load(i == 0, i + 1 < parts.len(), piece).is_ok(); if !loaded { break; } }
        if loaded {
            let (mut envelope, mut page) = (MimeEnvelope::default(), MimePartPage::default());
            let _ = state.fill_mime_envelope(&mut envelope);
            let _ = state.fill_mime_parts(0, &mut page);
            for part in page.page.as_slice() { if !part.filename.as_str().is_empty() { plain_name(part.filename.as_str()); } }
            for part in 0..page.parts.min(20) { let mut at = 0u32; while let Ok(chunk) = state.mime_part_chunk(part, at) { if chunk.is_empty() { break; } at += chunk.len() as u32; } }
        }
        let _ = state.mime_part_chunk(random.next() as u16, random.next() as u32);
        loaded
    });
}

/// The parser service's session, too large for a stack: all zeroes is its first state.
fn session() -> Box<mail_session_parse::MailSessionState> {
    let layout = std::alloc::Layout::new::<mail_session_parse::MailSessionState>();
    // Zeroes are a valid value of it, as its own test and the parser service start it.
    unsafe { let ptr = std::alloc::alloc_zeroed(layout); assert!(!ptr.is_null()); Box::from_raw(ptr.cast()) }
}

#[test]
fn mail_headers_and_flowed_text_are_decoded() {
    let samples: Vec<Vec<u8>> = ["=?UTF-8?B?0J/RgNC40LLQtdGC?= =?UTF-8?Q?_=D0=BC?= x", "text/plain; charset=\"utf-8\"; name*0*=UTF-8''a%20; name*1=b", "\"A \\\" B\" <a@mind.test>, g: b@mind.test, c@mind.test;, d@mind.test (D (e))", "> > one \r\n> > two\r\n three \r\n-- \r\n"].iter().map(|s| s.as_bytes().to_vec()).collect();
    fuzz("mail-header", 500_0022, 40_000, &samples, MAIL_WORDS, |input, random| {
        let text = String::from_utf8_lossy(input);
        let _ = (mime::decode_rfc2047(&text), mime::parse_media_header(&text, "text", "plain"), mime::qp_decode(input, true), mime::base64_decode(input), mime::base64_decode_tolerant(input));
        plain_name(&mime::sanitize_filename(&text));
        for charset in ["utf-8", "koi8-r", "windows-1251", "iso-8859-1", "utf-16", "utf-16be", "", &text] { let _ = mime::decode_charset(input, charset); }
        let delsp = random.below(2) == 0;
        let whole = mime::decode_flowed(&text, delsp);
        assert!(whole.len() <= text.len() + text.matches('>').count() + 1, "flowed text grew from {} to {} bytes", text.len(), whole.len());
        // The service's copies write into buffers of any size.
        let mut out = vec![0u8; random.below(300)];
        let mut work = vec![0u8; random.below(300)];
        let n = mail_session_parse::decode_rfc2047_into(input, &mut out); assert!(core::str::from_utf8(&out[..n]).is_ok());
        let n = mail_session_parse::sanitize_text_lossy_into(input, &mut out); shown(core::str::from_utf8(&out[..n]).unwrap());
        let n = mail_session_parse::sanitize_inline_lossy_into(input, &mut out); shown(core::str::from_utf8(&out[..n]).unwrap());
        let n = mail_session_parse::decode_charset_into(input, b"koi8-r", &mut out); assert!(core::str::from_utf8(&out[..n]).is_ok());
        let n = mail_session_parse::decode_flowed_into(&text, delsp, &mut work, &mut out); assert!(core::str::from_utf8(&out[..n]).is_ok());
        let mut name = [0u8; 128];
        let n = mail_session_parse::sanitize_filename_into(input, &mut name); plain_name(core::str::from_utf8(&name[..n]).unwrap());
        true
    });
}

const LINE_WORDS: &[&[u8]] = &[b"\r\n", b"* ", b"{5}\r\n", b"{4294967295}\r\n", b"{0}\r\n", b"{", b"NIL", b"(", b")", b"((((", b"\"", b"\\", b"BODY[]", b"FETCH", b"SEARCH", b"4294967296", b"3:4294967295", b"\0", "é".as_bytes(), b"250-", b"250 "];

#[test]
fn mail_servers_answers_are_read_however_cut() {
    use idl::parse::{ImapEvent, ImapKind, ImapUidPage};
    let letter = "From: Alice <a@mind.test>\r\nSubject: ) \"trap\" {99}\r\n\r\nLine {12}\r\n)\r\n";
    let samples: Vec<Vec<u8>> = [
        "* OK [CAPABILITY IMAP4rev2 AUTH=PLAIN] ready\r\n+ \r\na01 OK [CAPABILITY IMAP4rev2] in\r\n* LIST (\\HasNoChildren \\Sent) \"/\" \"Sent\"\r\n* STATUS \"INBOX\" (MESSAGES 4 UNSEEN 2 UIDNEXT 11 UIDVALIDITY 99)\r\n".into(),
        "* FLAGS (\\Seen \\Draft)\r\n* 4 EXISTS\r\n* SEARCH 3 7 10\r\n* ESEARCH (TAG \"a04\") UID ALL 3,7:9\r\na04 OK done\r\n* BYE out\r\n".into(),
        format!("* 1 FETCH (UID 10 FLAGS (\\Seen) RFC822.SIZE {0} ENVELOPE (\"Fri, 12 Dec 2026 01:00:00 +0000\" \"=?UTF-8?B?0J8=?=\" ((\"A\" NIL \"a\" \"mind.test\")) NIL NIL ((NIL NIL \"b\" \"mind.test\")) NIL NIL NIL \"<m@mind.test>\") BODY[] {{{0}}}\r\n{letter})\r\na05 OK FETCH\r\n", letter.len()),
    ].iter().map(|s| s.as_bytes().to_vec()).collect();
    let state = std::cell::RefCell::new(session());
    fuzz("imap", 500_0023, 20_000, &samples, LINE_WORDS, |input, random| {
        let mut whole = mail::ImapStream::new(64 * 1024);
        let at_once = whole.feed(input);
        let mut cut = mail::ImapStream::new(64 * 1024);
        let mut heard = Vec::new();
        let mut failed = None;
        for piece in pieces(input, random) { match cut.feed(piece) { Ok(some) => heard.extend(some), Err(e) => { failed = Some(e); break; } } }
        match (&at_once, &failed) {
            (Ok(all), None) => assert_eq!(all, &heard, "the same answers however the stream was cut"),
            (Err(_), Some(_)) => {}
            (Err(e), None) => panic!("refused whole ({e:?}) and taken in pieces"),
            (Ok(_), Some(e)) => panic!("taken whole and refused in pieces ({e:?})"),
        }
        let mut state = state.borrow_mut();
        state.imap_reset();
        let (mut event, mut uids) = (ImapEvent::default(), ImapUidPage::default());
        for piece in pieces(input, random) {
            if state.imap_feed(false, piece).is_err() { break; }
            for _ in 0..64 {
                if state.imap_next(&mut event).is_err() || event.kind == ImapKind::NeedMore { break; }
                shown(event.text.as_str()); shown(event.env_subject.as_str());
                state.fill_imap_search_page(random.next() as u16 % 300, &mut uids);
                let _ = state.imap_body_chunk(random.below(200) as u32);
            }
        }
        at_once.is_ok_and(|all| !all.is_empty())
    });
    let smtp: Vec<Vec<u8>> = ["220 mind.test ready\r\n250-mind.test\r\n250-AUTH PLAIN XOAUTH2\r\n250 SIZE 1000\r\n", "354 go\r\n550-5.1.1 no\r\n550 such user\r\n"].iter().map(|s| s.as_bytes().to_vec()).collect();
    fuzz("smtp", 500_0024, 30_000, &smtp, LINE_WORDS, |input, random| {
        // A piece may not be longer than an answer's limit: the program reads less at a time.
        let input = &input[..input.len().min(8192)];
        let at_once = mail::SmtpStream::new(8192).feed(input);
        let mut cut = mail::SmtpStream::new(8192);
        let mut heard = Vec::new();
        let mut failed = false;
        for piece in pieces(input, random) { match cut.feed(piece) { Ok(some) => heard.extend(some), Err(_) => { failed = true; break; } } }
        assert_eq!(at_once.is_err(), failed, "refused whole and in pieces alike");
        if let Ok(all) = &at_once { assert_eq!(all, &heard); for reply in all { for line in &reply.lines { shown(line); } } }
        at_once.is_ok_and(|all| !all.is_empty())
    });
}

const JSON_WORDS: &[&[u8]] = &[fuzz_inputs::JSON, b"null", b"true", b"false", b"0", b"-1", b"9223372036854775807", b"-9223372036854775808", b"18446744073709551615", b"1.5", b"1e99", b"{}", b"[]", b"[null]", b"[[[[[[[[[]]]]]]]]]", b"\"\"", b"\"\\u0000\"", b"\"\\u202eabc\"",
    b"\"\\u001b[31m\"", b"\"../../x\"", b"\"a/b\\\\c:d\"", "\"я\"".as_bytes(), "\"\u{1F600}\"".as_bytes(), b"\"\\ud83d\\ude00\"", b"\"private\"", b"\"https://mind.test/?max_id=1\"", b"\"javascript:alert(1)\"", b"\"\\r\\nX: y\"", b"\"2026-12-12T02:15:45.000Z\"",
    "\"2026-12-1\u{2}яT02:15:45\"".as_bytes(), "\"<p>я<a href='я'>ё</a><\"".as_bytes(), b"{\"id\":\"1\",\"username\":\"a\",\"acct\":\"a\"}", b"[{\"title\":\"x\",\"votes_count\":18446744073709551615}]", b"[{\"shortcode\":\"\",\"url\":\"x\"}]", b"[{\"file_id\":\"x\"}]"];
const TOKEN: &str = "123456789:AAH_testTokenSecret_0123456789abcdef";

#[test]
fn chat_answers_are_decoded() {
    let updates = r#"{"ok":true,"result":[{"update_id":500,"message":{"message_id":11,"date":1797040000,"from":{"id":42,"is_bot":false,"first_name":"Alice","username":"alice_m"},"chat":{"id":-1009876543210,"type":"supergroup","title":"MIND Lab"},
        "text":"Build \ud83d\ude00 \u041f","photo":[{"file_id":"small","width":320,"height":240,"file_size":12000},{"file_id":"large","width":1280,"height":960,"file_size":216064}],"reply_markup":{"inline_keyboard":[[{"text":"Yes","callback_data":"ok"},{"text":"Log","url":"https://mind.test/log"}]]}}},
        {"update_id":503,"edited_message":{"message_id":12,"date":1797040010,"edit_date":1797040025,"from":{"id":43,"is_bot":false,"first_name":"Bob"},"chat":{"id":43,"type":"private","first_name":"Bob"},"reply_to_message":{"message_id":11,"date":1,"chat":{"id":43,"type":"private"}},"caption":"Voice","voice":{"file_id":"v","duration":14,"file_size":8192},
        "document":{"file_id":"d","file_name":"report.pdf","mime_type":"application/pdf","file_size":512}}},{"update_id":504,"callback_query":{"id":"7","data":"ok","message":{"message_id":13,"date":2,"chat":{"id":1,"type":"group"}}}}]}"#;
    let samples: Vec<Vec<u8>> = [updates, r#"{"ok":true,"result":{"id":777000,"is_bot":true,"first_name":"MIND Bot","username":"mind_core_bot"}}"#, r#"{"ok":true,"result":{"file_id":"f","file_size":99,"file_path":"documents/file_42.pdf"}}"#,
        r#"{"ok":false,"error_code":429,"description":"Too Many Requests: retry after 7","parameters":{"retry_after":7}}"#, r#"{"ok":true,"result":true}"#].iter().map(|s| s.as_bytes().to_vec()).collect();
    fuzz("telegram", 500_0025, 20_000, &samples, JSON_WORDS, |input, _| {
        let Ok(doc) = telegram::TgJson::from_bytes_local(input) else { return false };
        let _ = (telegram::decode_get_me(&doc, Some(TOKEN)), telegram::decode_bool_result(&doc, None), telegram::decode_message_result(&doc, Some(TOKEN)));
        if let Ok(file) = telegram::decode_get_file(&doc, None) { if let Some(path) = &file.file_path { if let Ok(whole) = telegram::file_download_path(TOKEN, path) { assert!(!whole.split('/').any(|part| part == "..") && !whole.bytes().any(|b| b <= b' '), "{whole:?}"); } } }
        if let Ok(batch) = telegram::decode_get_updates(&doc, None) {
            for update in &batch.updates { if let Some(next) = batch.next_offset { assert!(next > update.update_id || update.update_id == i64::MAX, "the offset {next} goes past update {}", update.update_id); } }
            for message in batch.updates.iter().filter_map(|update| update.message.as_ref()) {
                // The message keeps what the server sent; a line for the screen is made from it.
                shown(&telegram::format_message_display(message, false));
                shown(&telegram::format_message_display(message, true));
                for media in &message.media { plain_name(&media.default_filename()); }
            }
        }
        true
    });
    let status = r#"{"id":"112","created_at":"2026-12-12T02:15:45.000Z","spoiler_text":"cw","sensitive":true,"visibility":"unlisted","replies_count":3,"reblogs_count":7,"favourites_count":19,"favourited":true,"account":{"id":"42","username":"alice","acct":"alice@remote.example","display_name":"Alice :c:","note":"<p>dev</p>","followers_count":120},
        "emojis":[{"shortcode":"c","url":"https://mind.test/c.png"}],"content":"<p>Hello <a href=\"https://mind.test/@bob\">@bob</a> <img alt=\":c:\" src=\"https://mind.test/e.png\"/></p>","media_attachments":[{"id":"9","type":"image","url":"https://mind.test/media/plot.png","description":"plot","meta":{"original":{"width":1280,"height":720}}}],
        "poll":{"id":"5","expired":false,"votes_count":10,"voted":true,"own_votes":[0],"options":[{"title":"a","votes_count":6},{"title":"b","votes_count":4}]},"reblog":{"id":"3","account":{"id":"1","username":"b","acct":"b"},"content":"<p>x</p>"}}"#;
    let samples: Vec<Vec<u8>> = [status.into(), format!("[{status}]"), format!("{{\"ancestors\":[{status}],\"descendants\":[]}}"),
        r#"{"domain":"mind.test","title":"T","version":"4.3.2","configuration":{"urls":{"streaming":"wss://s.mind.test"},"statuses":{"max_characters":750,"max_media_attachments":4}}}"#.into(),
        r#"{"notification_groups":[{"group_key":"f","most_recent_notification_id":"8801","notifications_count":2,"type":"favourite","status_id":"112","sample_account_ids":["7"]}],"accounts":[{"id":"7","username":"c","acct":"c"}],"statuses":[{"id":"112","account":{"id":"1","username":"m","acct":"m"},"content":"<p>p</p>"}]}"#.into(),
        r#"[{"id":"1","type":"mention","created_at":"2026-12-12T02:20:00.000Z","account":{"id":"7","username":"c","acct":"c"}}]"#.into(),
        r#"{"accounts":[],"statuses":[],"hashtags":[{"name":"mind","url":"https://mind.test/tags/mind"}]}"#.into(),
    ].iter().map(|s: &String| s.as_bytes().to_vec()).collect();
    fuzz("mastodon", 500_0026, 20_000, &samples, JSON_WORDS, |input, random| {
        let Ok(doc) = mastodon::MastJson::from_bytes_local(input) else { return false };
        let glyphs = random.below(2) == 0;
        let _ = (mastodon::decode_instance(&doc, None), mastodon::decode_relationship(&doc, None), mastodon::decode_search_results(&doc, None, glyphs), mastodon::decode_oauth_app(&doc, None), mastodon::decode_oauth_token(&doc, None));
        let mut statuses = mastodon::decode_statuses(&doc, None, glyphs).unwrap_or_default();
        statuses.extend(mastodon::decode_status(&doc, None, glyphs));
        if let Ok(context) = mastodon::decode_status_context(&doc, None, glyphs) { statuses.extend(context.ancestors); statuses.extend(context.descendants); }
        if let Ok(some) = mastodon::decode_notifications(&doc, None, glyphs) { statuses.extend(some.into_iter().filter_map(|n| n.status)); }
        for status in &statuses {
            shown(&status.content_text); shown(&status.spoiler_text); shown(&status.account.header_label()); shown(&status.short_timestamp());
            for media in &status.media_attachments { shown(&media.placeholder()); plain_name(&media.default_filename()); }
            if let Some(poll) = &status.poll { for line in poll.format_lines() { shown(&line); } }
        }
        true
    });
}

#[test]
fn event_streams_are_read_however_cut() {
    let samples: Vec<Vec<u8>> = ["\u{FEFF}: hi\nevent: update\ndata: {\"id\":\"1\",\"account\":{\"id\":\"1\",\"username\":\"a\",\"acct\":\"a\"},\"content\":\"<p>x</p>\"}\nid: 5\n\nevent: delete\ndata: 123\n\n", "retry: 3000\r\ndata: one\r\ndata: two\r\n\r\ndata\r\r", "event: notification\ndata: {\"id\":\"1\",\"type\":\"mention\"}\n\n"]
        .iter().map(|s| s.as_bytes().to_vec()).collect();
    fuzz("events", 500_0027, 30_000, &samples, &[b"\n\n", b"\r", b"\r\n", b"data:", b"data: {", b"event: update\n", b"id:", b"retry: 99999999999999999999\n", b"\0", b":", "\u{FEFF}".as_bytes()], |input, random| {
        let (mut at_once, mut heard) = (Vec::new(), Vec::new());
        let whole = sse::Stream::new(4096).feed(input, &mut |event| { at_once.push(event); true });
        let mut stream = sse::Stream::new(4096);
        let mut cut = Ok(true);
        for piece in pieces(input, random) { cut = stream.feed(piece, &mut |event| { heard.push(event); true }); if cut.is_err() { break; } }
        assert_eq!((whole.is_err(), &at_once), (cut.is_err(), &heard), "the same events however the stream was cut");
        for event in &at_once { let _ = mastodon::decode_stream_event_local(event, random.below(2) == 0); }
        !at_once.is_empty()
    });
}

#[test]
fn heads_and_cookies_are_read() {
    let samples: Vec<Vec<u8>> = [
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 12\r\nLink: <https://mind.test/api?max_id=5>; rel=\"next\", <https://mind.test/api?min_id=9>; rel=\"prev\"\r\nETag: \"x\"\r\nRetry-After: 5",
        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-9/20\r\nTransfer-Encoding: chunked\r\nConnection: close", "HTTP/1.0 302 Found\r\nLocation: ../other?x=1"].iter().map(|s| s.as_bytes().to_vec()).collect();
    fuzz("head", 500_0028, 40_000, &samples, &[b"\r\n", b"\n", b": ", b"Content-Length: 18446744073709551616", b"Content-Length: 5\r\n", b"Location: //x", b"bytes 0-18446744073709551615/*", b"<", b">", b"; rel=next", b"max_id=", "я".as_bytes(), b"\0", b" "], |input, _| {
        let page = mastodon::scan_raw_head_link(input);
        for id in [&page.max_id, &page.min_id].into_iter().flatten() { assert!(mastodon::is_valid_cursor_id(id), "{id:?}"); }
        let Ok(head) = http::parse_head(input) else { return false };
        let mut out = [0u8; 2048];
        for from in ["https://mind.test/a/b?c", "http://mind.test/"] {
            let from = http::Url::parse(from).unwrap();
            if let Ok(Some(next)) = http::redirect(&from, http::Method::Get, &head, 0, &mut out) { let to = &out[..next.length]; assert!(!to.iter().any(|b| *b <= b' ' || *b == 0x7F), "a redirect to {:?}", String::from_utf8_lossy(to)); }
        }
        true
    });
    let samples: Vec<Vec<u8>> = ["sid=abc123; Path=/a; Domain=mind.test; Max-Age=3600; Secure; HttpOnly; SameSite=Lax", "a=b; Expires=Fri, 12 Dec 2036 02:00:00 GMT", "x=\"y\"; Path=/; SameSite=None; Secure", "t=1; Max-Age=-1"].iter().map(|s| s.as_bytes().to_vec()).collect();
    fuzz("cookie", 500_0029, 40_000, &samples, &[b";", b"=", b"; Domain=", b"; Domain=test", b"; Domain=.mind.test", b"; Domain=evil.test", b"; Path=", b"; Max-Age=9223372036854775807", b"; Max-Age=99999999999999999999999", b"; Expires=", b"9999", b"\t", b"\r\nX: y", b"\n", "я".as_bytes(), b"\"", b","], |input, random| {
        let raw = String::from_utf8_lossy(input);
        let now = *random.pick(&[0u64, 1_797_040_000, u64::MAX - 5]);
        let mut jar = cookie::CookieJar::new();
        jar.allow_host("www.mind.test"); jar.allow_host("evil.test");
        let taken = !matches!(jar.ingest_set_cookie("www.mind.test", "/a/b", true, &raw, now), cookie::CookieOutcome::Rejected(_));
        assert_eq!(jar.cookie_header_for("evil.test", "/a/b", true, None, true, now), None, "a cookie of one site sent to another");
        if let Some(sent) = jar.cookie_header_for("www.mind.test", "/a/b", true, None, true, now) { assert!(!sent.bytes().any(|b| b < b' ' || b == 0x7F), "a control character in a Cookie header: {sent:?}"); }
        let kept = cookie::CookieJar::decode_persistent(&jar.encode_persistent(now), now);
        assert_eq!(kept.cookies().len(), jar.cookies().iter().filter(|c| c.persistent && c.expires_unix.is_none_or(|end| end > now)).count(), "what the file keeps");
        let _ = cookie::CookieJar::decode_persistent_checked(&raw, now);
        taken
    });
}

/// Keys as a person at the screen presses them, letters of commands among them.
fn some_key(random: &mut Random) -> keys::Key {
    if random.below(2) == 0 { keys::Key(keys::event(1 + random.below(15) as u16, 0, 0)) } else { keys::Key(keys::event(0, *random.pick(&['q', 'n', 'p', 'r', 'g', 'b', 'f', '/', 'l', 'v', 's', '1', '9', 'y', ' ', 'я', '\u{1F600}', 'c', 'm', 'd', 'a', 'u']) as u32, 0)) }
}

fn drawn(size: (usize, usize), draw: &mut dyn FnMut(&mut tui::Grid)) {
    let mut cells = vec![tui::Cell::BLANK; size.0 * size.1];
    draw(&mut tui::Grid::new(&mut cells, size.0, size.1));
}

#[test]
fn the_browsers_screen_shows_any_page() {
    fuzz("browser", 500_0030, 3000, &html_samples(), HTML_WORDS, |input, random| {
        let page = |input: &[u8], url: &str| view::LoadedDoc { url: url.into(), dom: html::ParsedDom::parse_local(input), raw_html: String::from_utf8_lossy(input).into_owned(), status_code: 200, content_type: "text/html".into(), charset_warning: None, byte_size: input.len(), is_https: true, cert_note: String::new() };
        let size = (*random.pick(&[1usize, 8, 40, 80, 200]), *random.pick(&[1usize, 3, 10, 24, 60]));
        let mut screen = view::BrowserView::new(page(input, random.pick(&["https://mind.test/a/я?q", "file:data/x.html", "http://mind.test"])), size.0);
        for _ in 0..12 {
            drawn(size, &mut |grid| { screen.draw(grid, &tui::DARK); });
            let _ = (screen.selected_target_summary(), screen.key(some_key(random)));
        }
        for link in screen.page.items.iter() { if let html::PageItemKind::Link { href, .. } = &link.kind { plain_name(&view::default_download_name(href)); } }
        true
    });
}

#[test]
fn the_mailbox_shows_any_letter() {
    let samples = mail_samples();
    fuzz("mailbox", 500_0031, 3000, &samples, MAIL_WORDS, |input, random| {
        let message = mime::parse_message(input);
        let text = String::from_utf8_lossy(input).into_owned();
        // Headers and pieces of the letter itself as the subjects and names a server may send.
        let piece = |random: &mut Random| { let chars: Vec<char> = text.chars().collect(); let at = random.below(chars.len()); html::sanitize_inline(&chars[at..(at + random.below(60)).min(chars.len())].iter().collect::<String>()) };
        let mut rows: Vec<mail_tui::EnvelopeRow> = (0..random.below(9) as u32).map(|uid| mail_tui::EnvelopeRow { uid, seen: random.below(2) == 0, flagged: false, answered: false, from: piece(random), subject: match random.below(4) { 0 => format!("Re: {}", piece(random)), 1 => "Привет".into(), 2 => message.subject.clone(), _ => piece(random) },
            date: message.date.clone(), message_id: random.pick(&["<a>", "<b>", "<c>", "", "я"]).to_string(), in_reply_to: random.pick(&["<a>", "<b>", "<c>", "", "<я"]).to_string(), size: random.next() }).collect();
        rows.push(mail_tui::EnvelopeRow { uid: 99, seen: false, flagged: true, answered: false, from: String::new(), subject: message.subject.clone(), date: String::new(), message_id: message.message_id.clone(), in_reply_to: message.in_reply_to.clone(), size: 0 });
        assert_eq!(mail_tui::thread_envelopes(&rows).len(), rows.len(), "every letter has its row");
        let file = mail_tui::encode_envelopes_cache(&rows);
        let kept = mail_tui::decode_envelopes_cache(&file);
        assert!(file.len() <= 15_360 && kept.len() == file.lines().count(), "the cache keeps {} letters in {} lines", kept.len(), file.lines().count());
        for (row, kept) in rows.iter().zip(&kept) { assert_eq!((row.uid, &row.from, &row.subject, &row.message_id, row.size), (kept.uid, &kept.from, &kept.subject, &kept.message_id, kept.size)); }
        let _ = mail_tui::decode_envelopes_cache(&text);
        let mut screen = mail_tui::MailScreen::new("a@mind.test".into(), "TLS".into());
        screen.set_folders(vec![mail_tui::FolderEntry { name: piece(random), special_use: String::new(), total: 4_294_967_295, unseen: 1 }], "INBOX");
        screen.set_envelopes(rows, Some(99));
        let letter = mail_tui::LoadedMail { folder: "INBOX".into(), uid: 99, from: message.from.first().map(|a| a.display()).unwrap_or_default(), reply_addr: message.from.first().map(|a| a.email.clone()).unwrap_or_default(), to: String::new(), cc: String::new(), date: message.date, subject: message.subject, message_id: message.message_id,
            references: message.references, remote_images_blocked: message.remote_images_blocked, body_from_html: message.body_from_html, body_text: message.body_text, attachments: message.attachments.iter().map(|a| (a.filename.clone(), a.media_type.clone(), a.data.len())).collect() };
        let size = (*random.pick(&[1usize, 8, 40, 80, 200]), *random.pick(&[1usize, 3, 10, 24, 60]));
        let start = random.below(4);
        for step in 0..14 {
            drawn(size, &mut |grid| { screen.draw(grid, &tui::DARK); });
            if step == start { screen.open_reader(letter.clone()); }
            if step == start + 4 { let draft = mail_tui::build_reply_draft(&letter); assert!(!draft.subject[4..].trim_start().to_ascii_lowercase().starts_with("re:"), "{:?}", draft.subject); screen.open_compose(draft, random.below(2) == 0); }
            let _ = screen.key(some_key(random));
        }
        true
    });
}
