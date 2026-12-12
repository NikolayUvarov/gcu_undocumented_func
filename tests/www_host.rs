//! Host unit and TUI grid tests for MIND Core's `www` text web browser (`255-COM-0008`).
//! Verifies `libmind::html` page layout, tables, forms, RFC 3986 URL resolution, RFC 6265 cookie jar
//! (off by default, no third-party cookies), credential-stripping redirect checks, and `BrowserView` TUI rendering.

#![allow(dead_code)]
extern crate alloc;

#[path = "../common/abi.rs"]
pub mod abi;
#[path = "../common/font16.rs"]
pub mod font16;
#[path = "../libmind/src/html.rs"]
pub mod html;
#[path = "../libmind/src/keys.rs"]
pub mod keys;
#[path = "../libmind/src/util.rs"]
pub mod util;
#[path = "../libmind/src/tui/mod.rs"]
pub mod tui;

#[path = "../www/src/cli.rs"]
pub mod cli;
#[path = "../www/src/cookie.rs"]
pub mod cookie;
#[path = "../www/src/view.rs"]
pub mod view;

use abi::*;
use cookie::{CookieJar, CookieOutcome, SameSite};
use html::{FormEnctype, FormMethod, MetaRefresh, PageItemKind};
use keys::{event, Key};
use tui::{Cell, Grid, DARK};
use view::{font_clean, BrowserAction, BrowserView, LoadedDoc};

fn k(code: u16) -> Key {
    Key(event(code, 0, 0))
}

fn c(ch: char) -> Key {
    Key(event(0, ch as u32, 0))
}

fn grid_row(grid: &Grid, y: usize) -> String {
    (0..grid.cols).map(|x| grid.get(x, y).ch).collect()
}

fn grid_text(grid: &Grid) -> String {
    (0..grid.rows)
        .map(|y| grid_row(grid, y))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn html_layout_headings_lists_tables_iframe_meta_refresh_and_sanitization() {
    let raw = r#"<!DOCTYPE html>
<html>
<head>
  <title>MIND &amp; Docs</title>
  <meta http-equiv="refresh" content="5; url=/next">
  <style>body { color: red; }</style>
  <script>fetch("https://evil.invalid/steal");</script>
</head>
<body>
  <h1>Section One</h1>
  <p hidden>Hidden attribute paragraph</p>
  <div style="display: none">Hidden CSS block</div>
  <noscript><p>Static HTML mode active.</p></noscript>
  <ul>
    <li>First bullet with <a href="/guide">Guide</a></li>
    <li>Second bullet</li>
  </ul>
  <dl>
    <dt>Term A</dt>
    <dd>Definition A</dd>
  </dl>
  <pre>fn main() {
    println!("ok");
}</pre>
  <table>
    <tr><th>Col</th><th>Val</th></tr>
    <tr><td>A</td><td>10</td></tr>
  </table>
  <iframe src="https://example.org/embed" title="Embedded Doc"></iframe>
  <p>Escape check: &#x1b;[31mRED&#x1b;[0m</p>
</body>
</html>"#;

    let page = html::parse_page(raw, 72);
    assert_eq!(page.title, "MIND & Docs");
    assert_eq!(
        page.meta_refresh,
        Some(MetaRefresh {
            seconds: 5,
            url: String::from("/next"),
        })
    );
    assert!(page.text.contains("# Section One"), "h1 rendered with # heading: {}", page.text);
    assert!(page.text.contains("Static HTML mode active."), "<noscript> must be shown");
    assert!(!page.text.contains("evil.invalid"), "<script> must never appear");
    assert!(!page.text.contains("color: red"), "<style> must never appear");
    assert!(!page.text.contains("Hidden attribute"), "hidden elements must be omitted");
    assert!(!page.text.contains("Hidden CSS block"), "display:none elements must be omitted");
    assert!(page.text.contains("Guide [1]"), "first body link takes [1]: {}", page.text);
    assert!(page.text.contains("Term A") && page.text.contains("  Definition A"));
    assert!(page.text.contains("fn main() {\n    println!(\"ok\");\n}"));
    assert!(page.text.contains("Col | Val"), "narrow table uses ASCII columns: {}", page.text);
    assert!(
        page.text.contains("[iframe: https://example.org/embed] [2]"),
        "iframe becomes a numbered link: {}",
        page.text
    );
    assert!(
        page.text.contains("[meta refresh after 5 s -> /next] [3]"),
        "meta refresh disclosed as explicit link without silent redirect: {}",
        page.text
    );
    assert!(!page.text.contains('\x1b'), "ANSI escapes must be stripped (MC-11.5)");

    // Wide table falls back to linear Row N records when narrower width is requested.
    let wide_table = "<table><tr><th>HeaderAlpha</th><th>HeaderBeta</th><th>HeaderGamma</th></tr>\
                      <tr><td>ValueOne111</td><td>ValueTwo222</td><td>ValueThree333</td></tr></table>";
    let narrow_page = html::parse_page(wide_table, 28);
    assert!(
        narrow_page.text.contains("Row 1:") && narrow_page.text.contains("ValueOne111"),
        "wide table must linearize cleanly on narrow screen: {}",
        narrow_page.text
    );
}

#[test]
fn html_forms_extraction_password_masking_and_urlencoded_submission() {
    let raw = r#"
    <form action="/login" method="post">
      <input type="hidden" name="csrf" value="tok_123">
      <input type="text" name="user" value="alice">
      <input type="password" name="pw" value="s3cr3t">
      <input type="checkbox" name="remember" value="yes" checked>
      <input type="radio" name="tier" value="std" checked>
      <input type="radio" name="tier" value="pro">
      <select name="lang">
        <option value="en">English</option>
        <option value="ru" selected>Russian</option>
      </select>
      <textarea name="note">hello world</textarea>
      <button type="submit" name="go" value="Sign In">Sign In</button>
    </form>"#;

    let page = html::parse_page(raw, 78);
    assert_eq!(page.forms.len(), 1);
    let form = &page.forms[0];
    assert_eq!(form.method, FormMethod::Post);
    assert_eq!(form.enctype, FormEnctype::UrlEncoded);
    assert_eq!(form.action, "/login");

    // Password value must never be rendered in clear text in the page buffer (MC-10.3).
    assert!(!page.text.contains("s3cr3t"), "password value leaked into page text: {}", page.text);
    assert!(page.text.contains("******"), "password must be masked with asterisks: {}", page.text);
    // Hidden field must not be a selectable visible item.
    assert!(
        !page.items.iter().any(|it| matches!(
            it.kind,
            PageItemKind::FormField { form_index: 0, field_index: 0 }
        )),
        "hidden input must not appear in selectable items"
    );

    let pairs = html::collect_form_pairs(form, Some(("go", "Sign In")));
    assert_eq!(
        pairs,
        vec![
            (String::from("csrf"), String::from("tok_123")),
            (String::from("user"), String::from("alice")),
            (String::from("pw"), String::from("s3cr3t")),
            (String::from("remember"), String::from("yes")),
            (String::from("tier"), String::from("std")),
            (String::from("lang"), String::from("ru")),
            (String::from("note"), String::from("hello world")),
            (String::from("go"), String::from("Sign In")),
        ]
    );
    let encoded = html::encode_form_urlencoded(&pairs);
    assert_eq!(
        encoded,
        "csrf=tok_123&user=alice&pw=s3cr3t&remember=yes&tier=std&lang=ru&note=hello+world&go=Sign+In"
    );
}

#[test]
fn rfc3986_url_resolution_and_dangerous_scheme_rejection() {
    let base = "https://docs.example.org:8443/a/b/index.html?old=1";
    assert_eq!(
        html::resolve_url(base, "sub/page.html#sec2").unwrap(),
        "https://docs.example.org:8443/a/b/sub/page.html"
    );
    assert_eq!(
        html::resolve_url(base, "../c/./item?x=1&y=2").unwrap(),
        "https://docs.example.org:8443/a/c/item?x=1&y=2"
    );
    assert_eq!(
        html::resolve_url(base, "/root.txt").unwrap(),
        "https://docs.example.org:8443/root.txt"
    );
    assert_eq!(
        html::resolve_url(base, "?fresh=yes").unwrap(),
        "https://docs.example.org:8443/a/b/index.html?fresh=yes"
    );
    assert_eq!(
        html::resolve_url(base, "//cdn.example.org/lib").unwrap(),
        "https://cdn.example.org/lib"
    );
    assert_eq!(
        html::resolve_url(base, "mailto:help@example.org").unwrap(),
        "mailto:help@example.org"
    );
    assert_eq!(
        html::resolve_url("file:data/docs/index.html", "sub.html").unwrap(),
        "file:data/docs/sub.html"
    );
    assert!(html::resolve_url(base, "javascript:alert(1)").is_err());
    assert!(html::resolve_url(base, "data:text/html,<h1>x</h1>").is_err());
}

#[test]
fn rfc6265_cookie_jar_consent_attributes_prefixes_and_third_party_block() {
    let mut jar = CookieJar::new();
    let now = 1_800_000_000;

    // Off by default: Set-Cookie is refused with NeedsConsent and never stored.
    assert_eq!(
        jar.ingest_set_cookie("app.example.org", "/portal/home", true, "sid=abc123; Path=/; Secure; HttpOnly", now),
        CookieOutcome::NeedsConsent {
            host: String::from("app.example.org"),
            name: String::from("sid"),
        }
    );
    assert!(jar.cookies().is_empty());
    assert_eq!(jar.cookie_header_for("app.example.org", "/portal/home", true, None, true, now), None);

    // Explicitly allow host.
    jar.allow_host("app.example.org");
    assert_eq!(
        jar.ingest_set_cookie(
            "app.example.org",
            "/portal/home",
            true,
            "sid=abc123; Domain=.example.org; Path=/; Max-Age=3600; Secure; HttpOnly; SameSite=Strict",
            now
        ),
        CookieOutcome::Stored(String::from("sid"))
    );
    assert_eq!(
        jar.ingest_set_cookie(
            "app.example.org",
            "/portal/home",
            true,
            "sub=leaf; Path=/portal; Max-Age=3600; SameSite=Lax",
            now
        ),
        CookieOutcome::Stored(String::from("sub"))
    );

    // Longest path comes first (RFC 6265 §5.4).
    assert_eq!(
        jar.cookie_header_for("app.example.org", "/portal/settings", true, Some("app.example.org"), true, now)
            .as_deref(),
        Some("sub=leaf; sid=abc123")
    );

    // Secure cookie `sid` is withheld over plain HTTP.
    assert_eq!(
        jar.cookie_header_for("app.example.org", "/portal/settings", false, None, true, now)
            .as_deref(),
        Some("sub=leaf")
    );

    // Cross-site non-top-level request sends ZERO cookies (no third-party cookies);
    // cross-site top-level GET sends SameSite=Lax (`sub`) but withholds SameSite=Strict (`sid`).
    assert_eq!(
        jar.cookie_header_for("app.example.org", "/portal/settings", true, Some("other.net"), false, now),
        None
    );
    assert_eq!(
        jar.cookie_header_for("app.example.org", "/portal/settings", true, Some("other.net"), true, now)
            .as_deref(),
        Some("sub=leaf")
    );

    // Public single-label TLD Domain attribute, mismatched Domain, and IPv4 Domain are rejected.
    assert!(matches!(
        jar.ingest_set_cookie("app.example.org", "/", true, "bad=1; Domain=org", now),
        CookieOutcome::Rejected(_)
    ));
    assert!(matches!(
        jar.ingest_set_cookie("app.example.org", "/", true, "bad=1; Domain=evil.org", now),
        CookieOutcome::Rejected(_)
    ));
    jar.allow_host("10.0.2.2");
    assert!(matches!(
        jar.ingest_set_cookie("10.0.2.2", "/", true, "bad=1; Domain=0.2.2", now),
        CookieOutcome::Rejected(_)
    ));

    // __Secure- and __Host- prefix enforcement.
    assert!(matches!(
        jar.ingest_set_cookie("app.example.org", "/", false, "__Secure-tok=1; Secure", now),
        CookieOutcome::Rejected(_)
    ));
    assert!(matches!(
        jar.ingest_set_cookie("app.example.org", "/", true, "__Host-tok=1; Secure; Domain=example.org; Path=/", now),
        CookieOutcome::Rejected(_)
    ));
    assert_eq!(
        jar.ingest_set_cookie("app.example.org", "/", true, "__Host-tok=ok; Secure; Path=/", now),
        CookieOutcome::Stored(String::from("__Host-tok"))
    );

    // Persistent round-trip and Max-Age=0 deletion.
    let saved = jar.encode_persistent(now + 10);
    let mut loaded = CookieJar::decode_persistent(&saved, now + 10);
    assert!(loaded.is_host_allowed("app.example.org"));
    assert_eq!(loaded.cookies().len(), 2);
    assert_eq!(loaded.cookies()[0].same_site, SameSite::Strict);

    assert_eq!(
        loaded.ingest_set_cookie("app.example.org", "/portal", true, "sub=; Path=/portal; Max-Age=0", now + 20),
        CookieOutcome::Deleted(String::from("sub"))
    );
    assert_eq!(loaded.cookies().len(), 1);
}

#[test]
fn cli_options_https_basic_auth_and_redirect_origin_checks() {
    // HTTP Basic auth over plain HTTP is refused at CLI parse time.
    let err = cli::parse_args(&cli::split("-u alice:secret --insecure-http http://example.com/").unwrap()).unwrap_err();
    assert!(err.contains("HTTPS only"), "unexpected error: {err}");

    let ok = cli::parse_args(&cli::split("--dump --links -u alice --width 60 https://example.com/docs").unwrap()).unwrap();
    assert!(ok.dump && ok.dump_links);
    assert_eq!(ok.width, 60);
    assert_eq!(ok.basic_user, Some((String::from("alice"), None)));
    assert_eq!(cli::basic_auth_header("Aladdin", b"open sesame"), "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ==");

    // Origin comparison strips credentials on scheme, host, or port change.
    assert!(cli::same_origin(true, "Example.ORG", 443, true, "example.org", 443));
    assert!(!cli::same_origin(true, "example.org", 443, false, "example.org", 80));
    assert!(!cli::same_origin(true, "example.org", 443, true, "sub.example.org", 443));
    assert!(!cli::same_origin(true, "example.org", 443, true, "example.org", 8443));

    // Save path validation allows only ram: and data/ without traversal.
    assert_eq!(cli::validate_save_path("ram:page.html").unwrap(), "ram:page.html");
    assert_eq!(cli::validate_save_path("data/downloads/doc.txt").unwrap(), "data/downloads/doc.txt");
    assert!(cli::validate_save_path("/etc/passwd").is_err());
    assert!(cli::validate_save_path("data/../secret").is_err());

    // Head extras scanner extracts Set-Cookie and charset cleanly.
    let raw_head = b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=\"ISO-8859-1\"\r\nSet-Cookie: a=1; Path=/\r\nSet-Cookie: b=2; Secure\r\n\r\n";
    let extras = cli::scan_raw_head_extras(raw_head);
    assert_eq!(extras.charset.as_deref(), Some("iso-8859-1"));
    assert!(!cli::is_utf8_compatible_charset(extras.charset.as_deref()));
    assert_eq!(extras.set_cookies.len(), 2);
}

#[test]
fn tui_browser_view_navigation_forms_plain_http_warning_and_glyph_fallback() {
    let html_src = r#"<html><head><title>Portal 🚀</title></head><body>
      <h1>Welcome</h1>
      <p><a href="/docs">Read Docs</a> and <a href="http://legacy.example.com/">Legacy HTTP</a></p>
      <form action="/submit" method="POST">
        <input type="text" name="q" value="init">
        <input type="password" name="pin" value="42">
        <button type="submit" name="send" value="Go">Go</button>
      </form>
    </body></html>"#;

    let doc = LoadedDoc {
        url: String::from("https://portal.example.org/"),
        raw_html: String::from(html_src),
        status_code: 200,
        content_type: String::from("text/html"),
        charset_warning: None,
        byte_size: html_src.len(),
        is_https: true,
        cert_note: String::from("TLS 1.3 verified via tlsroots.pem"),
    };
    let mut view = BrowserView::new(doc, 78);
    let mut cells = vec![Cell::BLANK; 80 * 24];
    let mut grid = Grid::new(&mut cells, 80, 24);
    view.draw(&mut grid, &DARK);
    let screen = grid_text(&grid);

    // Non-BMP rocket emoji outside font16::CODES is rendered losslessly as <U+1F680>.
    assert!(font_clean("Portal 🚀").contains("<U+1F680>"));
    assert!(screen.contains("<U+1F680>"), "top bar must show <U+1F680>: {screen}");
    assert!(screen.contains("[HTTPS]"), "HTTPS badge missing: {screen}");
    assert!(!screen.contains("42"), "password value must be masked in rendered grid");

    // Item [1] is /docs; pressing Enter navigates to https://portal.example.org/docs.
    assert_eq!(
        view.key(k(KEY_ENTER)),
        BrowserAction::Navigate(String::from("https://portal.example.org/docs"))
    );

    // Move Down to item [2] (http://legacy.example.com/): Navigate("http://...") triggers ask_plain_http in main.rs.
    assert_eq!(view.key(k(KEY_DOWN)), BrowserAction::None);
    assert_eq!(
        view.key(k(KEY_ENTER)),
        BrowserAction::Navigate(String::from("http://legacy.example.com/"))
    );
    view.ask_plain_http(String::from("http://legacy.example.com/"));
    view.draw(&mut grid, &DARK);
    assert!(
        grid_row(&grid, 22).contains("NOT encrypted"),
        "plain HTTP prompt must warn before connecting: {}",
        grid_row(&grid, 22)
    );
    assert_eq!(
        view.key(c('y')),
        BrowserAction::ConfirmPlainHttp(String::from("http://legacy.example.com/"))
    );

    // Move Down to item [3] (text input `q`), press Enter, replace with "rust", press Enter.
    assert_eq!(view.key(k(KEY_DOWN)), BrowserAction::None);
    assert_eq!(view.key(k(KEY_ENTER)), BrowserAction::None);
    for _ in 0..4 {
        view.key(k(KEY_BACKSPACE));
    }
    for ch in "mind".chars() {
        view.key(c(ch));
    }
    assert_eq!(view.key(k(KEY_ENTER)), BrowserAction::None);
    assert_eq!(view.page.forms[0].fields[0].value, "mind");

    // Jump directly to item [5] (submit button) and activate via digit '5' + Enter!
    assert_eq!(view.key(c('5')), BrowserAction::None);
    assert_eq!(
        view.key(k(KEY_ENTER)),
        BrowserAction::SubmitForm {
            form_index: 0,
            submit: Some((String::from("send"), String::from("Go"))),
        }
    );

    // Plain HTTP page displays [PLAIN HTTP - UNENCRYPTED] in the top bar.
    view.set_document(LoadedDoc {
        url: String::from("http://legacy.example.com/"),
        raw_html: String::from("<p>Plain body</p>"),
        status_code: 200,
        content_type: String::from("text/html"),
        charset_warning: None,
        byte_size: 18,
        is_https: false,
        cert_note: String::from("PLAIN HTTP (UNENCRYPTED)"),
    });
    view.draw(&mut grid, &DARK);
    assert!(
        grid_row(&grid, 0).contains("[PLAIN HTTP - UNENCRYPTED]"),
        "top row must flag plain HTTP: {}",
        grid_row(&grid, 0)
    );

    // Quit confirmation ('q' then 'y').
    assert_eq!(view.key(c('q')), BrowserAction::None);
    assert_eq!(view.key(c('y')), BrowserAction::Quit);
}
