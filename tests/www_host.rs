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
        dom: html::ParsedDom::parse_local(html_src.as_bytes()),
        raw_html: String::from(html_src),
        status_code: 200,
        content_type: String::from("text/html"),
        charset_warning: None,
        byte_size: html_src.len(),
        is_https: true,
        cert_note: cli::format_tls_peer(0x1302, 0x001d, "portal.example.org"),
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
    let plain_body = "<p>Plain body <a href=\"mailto:ops@example.org\">Mail Ops</a> <img src=\"/a.png\" alt=\"Logo\"> <img src=\"/b.png\"></p>";
    view.set_document(LoadedDoc {
        url: String::from("http://legacy.example.com/"),
        dom: html::ParsedDom::parse_local(plain_body.as_bytes()),
        raw_html: String::from(plain_body),
        status_code: 200,
        content_type: String::from("text/html"),
        charset_warning: None,
        byte_size: plain_body.len(),
        is_https: false,
        cert_note: String::from("PLAIN HTTP (UNENCRYPTED)"),
    });
    assert!(view.page.text.contains("[Logo]") && view.page.text.contains("[image]"), "{}", view.page.text);
    // Activating a `mailto:` link displays the address without following it (`issues/255` §3).
    assert_eq!(view.key(k(KEY_ENTER)), BrowserAction::None);
    assert!(view.status.contains("mailto address (shown, not followed): mailto:ops@example.org"));

    view.draw(&mut grid, &DARK);
    assert!(
        grid_row(&grid, 0).contains("[PLAIN HTTP - UNENCRYPTED]"),
        "top row must flag plain HTTP: {}",
        grid_row(&grid, 0)
    );

    // Bookmarks HTML round-trips through WHATWG DOM tree extraction (`data/apps/www/bookmarks.html`).
    let bm = vec![
        (String::from("MIND Core"), String::from("https://example.org/mind")),
        (String::from("RFC & Docs"), String::from("https://www.rfc-editor.org/rfc/rfc9110")),
    ];
    let bm_html = cli::encode_bookmarks_html(&bm);
    let bm_dom = html::ParsedDom::parse_local(bm_html.as_bytes());
    assert_eq!(bm_dom.extract_bookmarks(), bm);

    // Quit confirmation ('q' then 'y').
    assert_eq!(view.key(c('q')), BrowserAction::None);
    assert_eq!(view.key(c('y')), BrowserAction::Quit);
}

#[test]
fn rfc6265_cookie_date_expires_precedence_ordering_and_domain_conformance() {
    use cookie::{parse_cookie_date, COOKIE_STORE_HEADER};

    // 1. RFC 6265 §5.1.1 flexible cookie-date formats (RFC 1123, RFC 850 2-digit years, asctime, non-standard delimiters).
    assert_eq!(parse_cookie_date("Wed, 09 Jun 2021 10:18:14 GMT"), Some(1_623_233_894));
    assert_eq!(parse_cookie_date("Wednesday, 09-Jun-21 10:18:14 GMT"), Some(1_623_233_894));
    assert_eq!(parse_cookie_date("Wed Jun  9 10:18:14 2021"), Some(1_623_233_894));
    assert_eq!(parse_cookie_date("09/Jun/2021 10:18:14"), Some(1_623_233_894));
    // 2-digit year pivot: 70..99 -> 1970..1999; 00..69 -> 2000..2069.
    assert_eq!(parse_cookie_date("Thu, 01-Jan-70 00:00:05 GMT"), Some(5));
    assert_eq!(parse_cookie_date("Fri, 31-Dec-99 23:59:59 GMT"), Some(946_684_799));
    assert_eq!(parse_cookie_date("Sat, 01-Jan-00 00:00:00 GMT"), Some(946_684_800));
    assert_eq!(parse_cookie_date("Tue, 01-Jan-69 00:00:00 GMT"), Some(3_124_224_000));
    // Pre-1970 dates (>= 1601) parse as 0 so past Expires deletes existing cookies immediately.
    assert_eq!(parse_cookie_date("Mon, 01 Jan 1968 00:00:00 GMT"), Some(0));
    assert_eq!(parse_cookie_date("Mon, 01 Jan 1600 00:00:00 GMT"), None);
    // Leap-year calendar checks (2024 leap year valid; 2023 non-leap Feb 29 rejected; Apr 31 rejected; hour 24 rejected).
    assert!(parse_cookie_date("Thu, 29 Feb 2024 12:00:00 GMT").is_some());
    assert_eq!(parse_cookie_date("Wed, 29 Feb 2023 12:00:00 GMT"), None);
    assert_eq!(parse_cookie_date("Mon, 31 Apr 2024 12:00:00 GMT"), None);
    assert_eq!(parse_cookie_date("Mon, 01 Apr 2024 24:00:00 GMT"), None);

    let now = 1_623_200_000u64;
    let mut jar = CookieJar::new();
    jar.allow_host("sub.example.org");

    // 2. Expires future stores persistent cookie; past Expires deletes it; Max-Age takes precedence over past Expires!
    assert_eq!(
        jar.ingest_set_cookie(
            "sub.example.org",
            "/app/index",
            true,
            "exp_ok=v1; Expires=Wed, 09 Jun 2021 10:18:14 GMT; Path=/app; Secure; HttpOnly",
            now
        ),
        CookieOutcome::Stored(String::from("exp_ok"))
    );
    assert_eq!(
        jar.ingest_set_cookie(
            "sub.example.org",
            "/app/index",
            true,
            "both=keep; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Max-Age=600; Path=/app",
            now
        ),
        CookieOutcome::Stored(String::from("both"))
    );
    assert_eq!(
        jar.ingest_set_cookie(
            "sub.example.org",
            "/app/index",
            true,
            "exp_ok=gone; Expires=Thu, 01 Jan 1970 00:00:01 GMT; Path=/app",
            now
        ),
        CookieOutcome::Deleted(String::from("exp_ok"))
    );

    // 3. RFC 6265 §5.4 equal-length path ordering by creation time, preserved across value update (§5.3 step 11).
    assert_eq!(
        jar.ingest_set_cookie("sub.example.org", "/", true, "first=1; Path=/app", now),
        CookieOutcome::Stored(String::from("first"))
    );
    assert_eq!(
        jar.ingest_set_cookie("sub.example.org", "/", true, "second=2; Path=/app", now),
        CookieOutcome::Stored(String::from("second"))
    );
    // Updating `both` keeps its earlier creation sequence ahead of `first` and `second`.
    assert_eq!(
        jar.ingest_set_cookie("sub.example.org", "/", true, "both=updated; Path=/app", now),
        CookieOutcome::Stored(String::from("both"))
    );
    assert_eq!(
        jar.cookie_header_for("sub.example.org", "/app/page", true, None, true, now)
            .as_deref(),
        Some("both=updated; first=1; second=2")
    );
    // Path boundary check (§5.1.4): `/app` matches `/app` and `/app/page`, NOT `/apple`.
    assert_eq!(jar.cookie_header_for("sub.example.org", "/apple", true, None, true, now), None);

    // 4. RFC 6265 §5.2.3 Domain edge cases: empty `Domain=` becomes host-only; `..example.org` and `example.org.` rejected.
    assert_eq!(
        jar.ingest_set_cookie("sub.example.org", "/", true, "empty_dom=1; Domain=; Path=/", now),
        CookieOutcome::Stored(String::from("empty_dom"))
    );
    assert!(jar.cookies().iter().find(|c| c.name == "empty_dom").unwrap().host_only);
    assert!(matches!(
        jar.ingest_set_cookie("sub.example.org", "/", true, "dbl_dot=1; Domain=..example.org", now),
        CookieOutcome::Rejected(_)
    ));
    assert!(matches!(
        jar.ingest_set_cookie("sub.example.org", "/", true, "trail_dot=1; Domain=example.org.", now),
        CookieOutcome::Rejected(_)
    ));
    assert!(matches!(
        jar.ingest_set_cookie("sub.example.org", "/", true, "dot_only=1; Domain=.", now),
        CookieOutcome::Rejected(_)
    ));
    // SameSite=None without Secure is rejected.
    assert!(matches!(
        jar.ingest_set_cookie("sub.example.org", "/", true, "ssn=1; SameSite=None", now),
        CookieOutcome::Rejected(_)
    ));
    assert_eq!(
        jar.ingest_set_cookie("sub.example.org", "/", true, "ssn=1; SameSite=None; Secure", now),
        CookieOutcome::Stored(String::from("ssn"))
    );

    // 5. Explicit version transition check (`MC-12.4`): unversioned legacy cookie store text is refused with message.
    let encoded = jar.encode_persistent(now);
    assert!(encoded.starts_with(COOKIE_STORE_HEADER));
    assert!(CookieJar::decode_persistent_checked(&encoded, now).is_ok());
    let legacy = "allow\tsub.example.org\ncookie\ta\t1\tsub.example.org\t1\t/\t1\t0\tLax\t1900000000\n";
    let err = CookieJar::decode_persistent_checked(legacy, now).unwrap_err();
    assert!(err.contains("MC-12.4"), "expected explicit transition refusal: {err}");
}

#[test]
fn parse_service_streaming_html_chunks_bounds_and_utf8_pieces() {
    use html::whatwg::{utf8_piece, HtmlSessionState};

    // Complex broken HTML document exercising entities, comments, script double-escape, foster parenting, UTF-8, and long text/attrs.
    let long_url = format!("https://example.org/path/{}", "segment-".repeat(45)); // > 360 B (> 192 B attr inline cap)
    let long_para = "Capability security &noti; 🚀 — ".repeat(48); // > 1500 B (> 1024 B piece cap)
    let doc_html = format!(
        "<!DOCTYPE html><!-- lead -- comment --><html><head><title>Chunk &amp; Stream</title>\
         <meta charset=\"utf-8\"><script><!--\nvar s = '<script>ignored</script>';\n--></script></head>\
         <body><table>fostered<b>bold<i>italic</b>still-italic</i><tr><td><a href=\"{long_url}\">DeepLink</a></td></tr></table>\
         <p>{long_para}</p></body></html>"
    );

    let baseline = html::ParsedDom::parse_local(doc_html.as_bytes());
    assert_eq!(baseline.detected_charset().as_deref(), Some("utf-8"));

    // Allocate one zeroed HtmlSessionState on the heap and verify streaming 1-byte, 7-byte, and 61-byte chunks
    // yield the exact same ParsedDom tree as one-shot parsing!
    let layout = std::alloc::Layout::new::<HtmlSessionState>();
    let mut state: Box<HtmlSessionState> = unsafe {
        let ptr = std::alloc::alloc_zeroed(layout) as *mut HtmlSessionState;
        Box::from_raw(ptr)
    };
    // Calling feed_chunk with clear=false before clear=true must be refused.
    assert!(state.feed_chunk(false, false, b"<p>bad</p>").is_err());

    for step in [1usize, 7, 61] {
        let bytes = doc_html.as_bytes();
        let mut off = 0usize;
        while off < bytes.len() {
            let end = (off + step).min(bytes.len());
            state.feed_chunk(off == 0, end < bytes.len(), &bytes[off..end]).unwrap();
            off = end;
        }
        let streamed = html::ParsedDom::from_arena(&state.arena);
        assert_eq!(streamed, baseline, "chunk size {step} diverged from one-shot WHATWG DOM tree");
    }

    // Verify utf8_piece never splits multi-byte UTF-8 characters and rejects mid-character or past-end offsets.
    let mut rebuilt = String::new();
    let mut off = 0usize;
    while off < long_para.len() {
        let piece = utf8_piece(&long_para, off, 192).expect("valid char boundary");
        assert!(!piece.is_empty() && piece.len() <= 192);
        rebuilt.push_str(piece);
        off += piece.len();
    }
    assert_eq!(rebuilt, long_para);
    let rocket_pos = long_para.find('🚀').unwrap();
    assert_eq!(utf8_piece(&long_para, rocket_pos + 1, 64), None, "mid-UTF-8 offset must be rejected");
    assert_eq!(utf8_piece(&long_para, long_para.len() + 1, 64), None, "past-end offset must be rejected");
}

#[test]
fn html5lib_tokenizer_and_tree_construction_conformance_corpus() {
    use html::whatwg::*;

    fn hex_enc(b: &[u8]) -> String {
        let mut s = String::with_capacity(b.len() * 2);
        for &x in b {
            s.push_str(&format!("{x:02x}"));
        }
        s
    }
    fn hex_dec(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    struct Collector {
        tokens: Vec<String>,
        chars: String,
        cdata_ok: bool,
    }
    impl Collector {
        fn flush(&mut self) {
            if !self.chars.is_empty() {
                let c = core::mem::take(&mut self.chars);
                self.tokens.push(format!("CH|{}", hex_enc(c.as_bytes())));
            }
        }
    }
    impl TokenSink for Collector {
        fn in_foreign_not_html(&self) -> bool {
            self.cdata_ok
        }
        fn on_doctype(&mut self, name: Option<&str>, pub_id: Option<&str>, sys_id: Option<&str>, force_quirks: bool) {
            self.flush();
            let nm = name.map(|x| hex_enc(x.as_bytes())).unwrap_or_else(|| String::from("-"));
            let pb = pub_id.map(|x| hex_enc(x.as_bytes())).unwrap_or_else(|| String::from("-"));
            let sy = sys_id.map(|x| hex_enc(x.as_bytes())).unwrap_or_else(|| String::from("-"));
            self.tokens
                .push(format!("DT|{nm}|{pb}|{sy}|{}", if !force_quirks { 1 } else { 0 }));
        }
        fn on_start_tag(&mut self, name: &str, attrs: &[TokenAttr], pool: &[u8], self_closing: bool) -> Option<TokState> {
            self.flush();
            let mut pairs: Vec<(String, String)> = attrs
                .iter()
                .map(|a| {
                    let k = std::str::from_utf8(&pool[a.name_off as usize..a.name_off as usize + a.name_len as usize])
                        .unwrap()
                        .to_string();
                    let v = std::str::from_utf8(&pool[a.val_off as usize..a.val_off as usize + a.val_len as usize])
                        .unwrap()
                        .to_string();
                    (k, v)
                })
                .collect();
            pairs.sort_by(|a, b| a.0.cmp(&b.0));
            let astr = pairs
                .iter()
                .map(|(k, v)| format!("{}={}", hex_enc(k.as_bytes()), hex_enc(v.as_bytes())))
                .collect::<Vec<_>>()
                .join(",");
            self.tokens.push(format!(
                "ST|{}|{astr}|{}",
                hex_enc(name.as_bytes()),
                if self_closing { 1 } else { 0 }
            ));
            None
        }
        fn on_end_tag(&mut self, name: &str, _self_closing: bool) {
            self.flush();
            self.tokens.push(format!("ET|{}", hex_enc(name.as_bytes())));
        }
        fn on_comment(&mut self, text: &str) {
            self.flush();
            self.tokens.push(format!("CM|{}", hex_enc(text.as_bytes())));
        }
        fn on_chars(&mut self, text: &str) {
            self.chars.push_str(text);
        }
        fn on_eof(&mut self) {
            self.flush();
        }
    }

    fn dump_tree(arena: &HtmlArena, id: u16, indent: usize, out: &mut String) {
        let n = &arena.nodes[id as usize];
        let pad = " ".repeat(indent);
        match n.kind {
            DomKind::Document => {
                let mut ch = n.first_child;
                while ch != NONE_ID {
                    dump_tree(arena, ch, 0, out);
                    ch = arena.nodes[ch as usize].next_sib;
                }
            }
            DomKind::Doctype => {
                let nm = arena.node_name(id);
                let txt = arena.node_text(id);
                if txt.is_empty() {
                    out.push_str(&format!("| {pad}<!DOCTYPE {nm}>\n"));
                } else {
                    let (p, s) = txt.split_once('\n').unwrap_or((txt, ""));
                    out.push_str(&format!("| {pad}<!DOCTYPE {nm} \"{p}\" \"{s}\">\n"));
                }
            }
            DomKind::Text => out.push_str(&format!("| {pad}\"{}\"\n", arena.node_text(id))),
            DomKind::Comment => out.push_str(&format!("| {pad}<!-- {} -->\n", arena.node_text(id))),
            DomKind::Fragment => {
                out.push_str(&format!("| {pad}content\n"));
                let mut ch = n.first_child;
                while ch != NONE_ID {
                    dump_tree(arena, ch, indent + 2, out);
                    ch = arena.nodes[ch as usize].next_sib;
                }
            }
            DomKind::Element => {
                let nm = arena.node_name(id);
                let disp = match n.ns {
                    DomNs::Html => nm.to_string(),
                    DomNs::Svg => format!("svg {nm}"),
                    DomNs::MathMl => format!("math {nm}"),
                };
                out.push_str(&format!("| {pad}<{disp}>\n"));
                let mut attrs: Vec<(String, String)> = (0..n.attr_count as usize)
                    .map(|k| {
                        let a = arena.attrs[n.attr_first as usize + k];
                        (
                            arena.slice(a.name_off, a.name_len as u32).to_string(),
                            arena.slice(a.val_off, a.val_len).to_string(),
                        )
                    })
                    .collect();
                attrs.sort_by(|a, b| a.0.cmp(&b.0));
                for (ak, av) in attrs {
                    out.push_str(&format!("| {}  {ak}=\"{av}\"\n", pad));
                }
                let mut ch = n.first_child;
                while ch != NONE_ID {
                    dump_tree(arena, ch, indent + 2, out);
                    ch = arena.nodes[ch as usize].next_sib;
                }
            }
        }
    }

    let corpus = include_str!("www_html5lib_corpus.txt");
    let mut tok = HtmlTokenizer::new();
    let layout = std::alloc::Layout::new::<HtmlSessionState>();
    let mut state: Box<HtmlSessionState> = unsafe {
        let ptr = std::alloc::alloc_zeroed(layout) as *mut HtmlSessionState;
        Box::from_raw(ptr)
    };

    let mut tok_passed = 0usize;
    let mut tree_passed = 0usize;
    for (line_no, line) in corpus.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        match cols[0] {
            "TOK" => {
                let (file, st_name, last_tag, inp_hex, exp) = (cols[1], cols[2], cols[3], cols[4], cols[5]);
                let st = match st_name {
                    "Data state" => TokState::Data,
                    "RCDATA state" => TokState::Rcdata,
                    "RAWTEXT state" => TokState::Rawtext,
                    "Script data state" => TokState::ScriptData,
                    "PLAINTEXT state" => TokState::Plaintext,
                    "CDATA section state" => TokState::Cdata,
                    other => panic!("unknown state {other}"),
                };
                tok.reset();
                tok.state = st;
                if !last_tag.is_empty() {
                    tok.set_last_start_tag(last_tag);
                }
                let inp = hex_dec(inp_hex);
                let mut col = Collector {
                    tokens: Vec::new(),
                    chars: String::new(),
                    cdata_ok: st == TokState::Cdata,
                };
                tok.feed(&inp, true, &mut col);
                let got = col.tokens.join(";");
                assert_eq!(
                    got,
                    exp,
                    "html5lib tokenizer mismatch at line {} ({file} / {st_name}, input={:?})",
                    line_no + 1,
                    String::from_utf8_lossy(&inp)
                );
                tok_passed += 1;
            }
            "TREE" => {
                let (file, scr_s, inp_hex, exp_hex) = (cols[1], cols[2], cols[3], cols[4]);
                let scripting = scr_s == "1";
                let inp = hex_dec(inp_hex);
                let exp = String::from_utf8(hex_dec(exp_hex)).unwrap();
                state.parse_oneshot(&inp, scripting);
                let mut got = String::new();
                dump_tree(&state.arena, 0, 0, &mut got);
                assert_eq!(
                    got,
                    exp,
                    "html5lib tree-construction mismatch at line {} ({file}, input={:?})",
                    line_no + 1,
                    String::from_utf8_lossy(&inp)
                );
                tree_passed += 1;
            }
            other => panic!("unexpected record {other}"),
        }
    }

    assert_eq!(tok_passed, 1209, "expected all 1,209 html5lib tokenizer runs to pass");
    assert_eq!(tree_passed, 683, "expected all 683 html5lib tree-construction cases to pass");
}
