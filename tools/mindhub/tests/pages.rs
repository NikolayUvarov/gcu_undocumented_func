//! The hub's pages for a person in a browser (100003-APP-0155, 100003-APP-0400): script-free responsive HTML + CSS
//! under strict `Content-Security-Policy`, step-by-step 30-minute sign-in cards, structured request composer with
//! option cards and character/byte hints, semantic status/kind/role pills, proposal consent forms, and HTML escaping
//! (`MC-11.5`).

use ed25519_dalek::SigningKey;
use improve_proto::form::{DeviceKind, Joining, Kind, Registration, Request, Visibility};
use improve_proto::wire;
use mindhub::client::{Client, Reply};
use mindhub::http::PAGE_POLICY;
use mindhub::server::{self, Options};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn key(n: u8) -> SigningKey { SigningKey::from_bytes(&[n; 32]) }
fn public(n: u8) -> String { improve_proto::hex(key(n).verifying_key().as_bytes()) }

fn ok(r: Reply) -> String { assert!(r.status < 400, "{} {}", r.status, r.text()); r.text() }

fn assert_script_free_csp(r: &Reply, label: &str) {
    assert_eq!(r.header("Content-Security-Policy"), Some(PAGE_POLICY), "{label}: CSP header");
    let html = r.text();
    // Inspect every actual HTML tag `<...>` (escaped `&lt;...&gt;` user text is not a tag).
    for chunk in html.split('<').skip(1) {
        let tag = chunk.split('>').next().unwrap_or("").to_ascii_lowercase();
        assert!(!tag.starts_with("script") && !tag.starts_with("/script"), "{label}: unexpected <script> tag: <{tag}>");
        assert!(!tag.contains("javascript:"), "{label}: unexpected javascript: URI in <{tag}>");
        for ev in ["onclick=", "onload=", "onerror=", "onsubmit=", "onchange="] {
            assert!(!tag.contains(ev), "{label}: unexpected inline handler {ev} in <{tag}>");
        }
    }
    assert!(html.contains("@media (prefers-color-scheme: dark)"), "{label}: missing dark theme rules");
    assert!(html.contains("@media (max-width:760px)"), "{label}: missing responsive mobile rules");
}

fn form(fields: &[(&str, &str)]) -> Vec<u8> {
    fields.iter().map(|(k, v)| format!("{k}={}", v.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>()))
        .collect::<Vec<_>>().join("&").into_bytes()
}

fn start_hub(conf: &str) -> (std::path::PathBuf, String, Arc<AtomicU64>) {
    let dir = std::env::temp_dir().join(format!("mindhub-pages-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("hub.conf"), conf).unwrap();
    let shared = server::open(&dir).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let now = Arc::new(AtomicU64::new(1_800_000_000_000));
    let clock_now = now.clone();
    let options = Options { clock: Arc::new(move || clock_now.load(Ordering::SeqCst)), ..Options::new() };
    std::thread::spawn(move || server::serve(listener, Arc::new(Mutex::new(shared)), options));
    (dir, url, now)
}

#[test]
fn a_proposal_is_answered_from_its_page() {
    let (dir, url, _) = start_hub(&format!("admin maintainer {}\nagent APP intake {}\nagent APP track {}\n", public(1), public(2), public(3)));
    let (mut admin, mut intake, mut track, mut user, mut browser) = (Client::new(&url, &[], key(1)).unwrap(), Client::new(&url, &[], key(2)).unwrap(),
        Client::new(&url, &[], key(3)).unwrap(), Client::new(&url, &[], key(7)).unwrap(), Client::new(&url, &[], key(9)).unwrap());
    // A user, approved, with a request the track proposes on.
    let reg = Registration { public_key: user.public_key(), name: "phone".into(), kind: DeviceKind::Host, platform: "test".into(), version: "1".into(),
                             joining: Joining::NewUser { display_name: "Dana".into() }, contact: None, work: None };
    let v = ok(user.call("POST", "/hub/v1/devices", wire::encode_registration(&reg).as_bytes()).unwrap());
    let device = v.split("\"device\":\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    ok(admin.call("POST", &format!("/hub/admin/v1/devices/{device}/decision"), br#"{"api":"hub-api 3","decision":"approve","text":"Welcome"}"#).unwrap());
    let request = Request { client_id: "00112233aabbccdd".into(), kind: Kind::Improvement, title: "Two cameras".into(), text: "Switch between them".into(), visibility: Visibility::Public,
                            security: false, named: false, attachments: vec![] };
    ok(user.call("POST", "/hub/v1/requests", wire::encode_request(&request).as_bytes()).unwrap());
    ok(intake.call("POST", "/hub/agent/v1/requests/1/state", br#"{"api":"hub-api 3","to":"accepted","reason":"cameras","track":"APP","task":"158-APP-9999"}"#).unwrap());
    let v = ok(track.call("POST", "/hub/agent/v1/requests/1/messages", br#"{"api":"hub-api 3","kind":"proposal","text":"A key n to the next camera"}"#).unwrap());
    let p = v.split("\"n\":").nth(1).unwrap().split(|c: char| !c.is_ascii_digit()).next().unwrap().to_string();
    // The browser, signed in by a pairing code, sees the proposal waiting and its three answers.
    let code = ok(user.call("POST", "/hub/v1/devices/pair", b"").unwrap()).split("\"code\":\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    let r = browser.plain("POST", "/hub/sign-in", &[("Content-Type", "application/x-www-form-urlencoded".into())], &form(&[("code", &code)])).unwrap();
    let session = r.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("set-cookie")).map(|(_, v)| v.split(';').next().unwrap().to_string()).unwrap();
    let home = ok(browser.plain("GET", "/hub/", &[("Cookie", session.clone())], b"").unwrap());
    assert!(home.contains("a proposal for you"), "{home}");
    let page = ok(browser.plain("GET", "/hub/requests/1", &[("Cookie", session.clone())], b"").unwrap());
    assert!(page.contains(&format!("<h2>Proposal #{p}</h2>")) && page.contains("name=consent value=accept") && page.contains("name=consent value=decline"), "{page}");
    let t = page.split("name=t value=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    // A correction with no words is refused; an acceptance with none is taken, and the track reads it.
    let r = browser.plain("POST", "/hub/requests/1/messages", &[("Cookie", session.clone())], &form(&[("t", &t), ("kind", "answer"), ("answers", &p), ("text", ""), ("consent", "correct")])).unwrap();
    assert_eq!(r.status, 400, "{}", r.text());
    let r = browser.plain("POST", "/hub/requests/1/messages", &[("Cookie", session.clone())], &form(&[("t", &t), ("kind", "answer"), ("answers", &p), ("text", ""), ("consent", "accept")])).unwrap();
    assert!(r.status < 400, "{} {}", r.status, r.text());
    let thread = ok(track.call("GET", "/hub/agent/v1/requests/1", b"").unwrap());
    assert!(thread.contains(&format!(r#""answers":{p},"consent":"accept""#)), "{thread}");
    let page = ok(browser.plain("GET", "/hub/requests/1", &[("Cookie", session)], b"").unwrap());
    assert!(!page.contains(&format!("<h2>Proposal #{p}</h2>")) && page.contains(&format!("to #{p}: accepted")) && page.contains("accepted by its user"), "{page}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sign_in_composer_badges_escaping_and_30_minute_codes() {
    let (dir, url, clock) = start_hub(&format!(
        "admin maintainer {}\nagent SUP intake {}\nagent APP track {}\n",
        public(1), public(2), public(3),
    ));
    let (mut admin, mut intake, mut track, mut user, mut browser) = (
        Client::new(&url, &[], key(1)).unwrap(),
        Client::new(&url, &[], key(2)).unwrap(),
        Client::new(&url, &[], key(3)).unwrap(),
        Client::new(&url, &[], key(8)).unwrap(),
        Client::new(&url, &[], key(10)).unwrap(),
    );

    // 1. Signed-out user and admin sign-in pages: 30-minute 1-2-3 steps, monospace 8-char code field, strict CSP.
    for path in ["/hub/", "/hub/sign-in"] {
        let r = browser.plain("GET", path, &[], b"").unwrap();
        assert_eq!(r.status, 200, "{path}");
        assert_script_free_csp(&r, path);
        let html = r.text();
        assert!(html.contains("<ol class=steps>") && html.contains("improve pair") && html.contains("30 minutes"), "{html}");
        assert!(html.contains("name=code") && html.contains("maxlength=8") && html.contains("autocomplete=one-time-code")
            && html.contains("autocapitalize=characters") && html.contains("spellcheck=false"), "{html}");
    }
    let admin_out = browser.plain("GET", "/hub/admin/", &[], b"").unwrap();
    assert_eq!(admin_out.status, 200);
    assert_script_free_csp(&admin_out, "/hub/admin/ signed-out");
    assert!(admin_out.text().contains("mindhub admin-code") && admin_out.text().contains("30 minutes"), "{}", admin_out.text());

    // Invalid code renders the error callout banner with status 403 and remains script-free.
    let bad = browser.plain("POST", "/hub/sign-in", &[("Content-Type", "application/x-www-form-urlencoded".into())], &form(&[("code", "22222222")])).unwrap();
    assert_eq!(bad.status, 403);
    assert_script_free_csp(&bad, "refused sign-in");
    assert!(bad.text().contains("callout-bad") && bad.text().contains("role=alert") && bad.text().contains("Could not sign in"), "{}", bad.text());

    // 2. Register and approve a user whose display name contains HTML characters (MC-11.5), then raise trust to band 2.
    let reg = Registration {
        public_key: user.public_key(), name: "desk<1>".into(), kind: DeviceKind::Host, platform: "linux".into(),
        version: "1".into(), joining: Joining::NewUser { display_name: "Ada & <Co>".into() }, contact: None, work: None,
    };
    let v = ok(user.call("POST", "/hub/v1/devices", wire::encode_registration(&reg).as_bytes()).unwrap());
    let device = v.split("\"device\":\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    ok(admin.call("POST", &format!("/hub/admin/v1/devices/{device}/decision"), br#"{"api":"hub-api 3","decision":"approve","text":"Welcome"}"#).unwrap());
    ok(admin.call("POST", "/hub/admin/v1/users/1/trust", br#"{"api":"hub-api 3","trust":300,"reason":"band 2 tester"}"#).unwrap());

    // Pairing code carries a 30-minute lifetime (CODE_MS = 1_800_000 ms): valid at +29 min, expired at +30 min.
    let t0 = clock.load(Ordering::SeqCst) as i64;
    let pair_reply = user.call("POST", "/hub/v1/devices/pair", b"").unwrap();
    assert_eq!(pair_reply.status, 201);
    let pair_json = pair_reply.json();
    let code = pair_json.get("code").unwrap().as_str().unwrap().to_string();
    let until_ms = pair_json.get("until_ms").unwrap().as_int().unwrap();
    assert_eq!(until_ms - t0, 30 * 60_000);
    let exp_code = user.call("POST", "/hub/v1/devices/pair", b"").unwrap().json().get("code").unwrap().as_str().unwrap().to_string();

    clock.fetch_add(29 * 60_000, Ordering::SeqCst);
    let r = browser.plain("POST", "/hub/sign-in", &[("Content-Type", "application/x-www-form-urlencoded".into())], &form(&[("code", &code)])).unwrap();
    assert_eq!(r.status, 303);
    let set_cookie = r.header("Set-Cookie").unwrap().to_string();
    assert!(set_cookie.contains("Secure") && set_cookie.contains("HttpOnly") && set_cookie.contains("SameSite=Strict"), "{set_cookie}");
    let session = set_cookie.split(';').next().unwrap().to_string();

    // At +30 minutes, the unused second code is expired and refused with 403.
    clock.fetch_add(60_000, Ordering::SeqCst);
    let exp_r = browser.plain("POST", "/hub/sign-in", &[("Content-Type", "application/x-www-form-urlencoded".into())], &form(&[("code", &exp_code)])).unwrap();
    assert_eq!(exp_r.status, 403);
    assert!(exp_r.text().contains("callout-bad"), "{}", exp_r.text());

    // Advance one day so band 2's request bucket is full (burst 3).
    clock.fetch_add(24 * 3_600_000, Ordering::SeqCst);
    // Already signed-in GET /hub/sign-in redirects cleanly to /hub/.
    assert_eq!(browser.plain("GET", "/hub/sign-in", &[("Cookie", session.clone())], b"").unwrap().status, 303);

    // 3. Signed-in home: topbar identity pill, composer option cards, 120-char and 8192-byte hints, escaped display name.
    let home_r = browser.plain("GET", "/hub/", &[("Cookie", session.clone())], b"").unwrap();
    assert_eq!(home_r.status, 200);
    assert_script_free_csp(&home_r, "/hub/ signed-in");
    let home = home_r.text();
    assert!(home.contains("Ada &amp; &lt;Co&gt;") && home.contains("desk&lt;1&gt;") && home.contains("band 2"), "{home}");
    assert!(home.contains("aria-current=\"page\">Your requests</a>") && home.contains("Sign out"), "{home}");
    for expected in [
        "type=radio name=kind value=fault",
        "type=radio name=kind value=improvement",
        "type=radio name=kind value=capability",
        "maxlength=120",
        "Up to 120 characters",
        "maxlength=8192",
        "Plain text, up to 8 192 bytes — never paste private keys or passwords",
        "type=radio name=visibility value=public checked",
        "type=radio name=visibility value=private",
        "type=checkbox name=security value=yes",
        "SECURITY.md",
        "type=checkbox name=named value=yes",
    ] {
        assert!(home.contains(expected), "missing {expected:?} in {home}");
    }

    // 4. File a public named request with HTML metacharacters, and a security request (forced private, never on board).
    let t = home.split("name=t value=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    let r1 = browser.plain("POST", "/hub/requests", &[("Cookie", session.clone())], &form(&[
        ("t", &t), ("client_id", "browserreq0001"), ("kind", "improvement"),
        ("title", "Cleaner <hub> sign-in & composer"), ("text", "Line 1 <img src=x onerror=alert(1)>\nLine 2"),
        ("visibility", "public"), ("named", "yes"),
    ])).unwrap();
    assert_eq!(r1.status, 303);
    assert_eq!(r1.header("Location"), Some("/hub/requests/1"));

    let r2 = browser.plain("POST", "/hub/requests", &[("Cookie", session.clone())], &form(&[
        ("t", &t), ("client_id", "browserreq0002"), ("kind", "fault"),
        ("title", "Private security report"), ("text", "Routes via SECURITY.md"),
        ("visibility", "public"), ("security", "yes"),
    ])).unwrap();
    assert_eq!(r2.status, 303);

    // 5. Advance request #1 through SUP intake -> APP track in-progress + result block, and check thread, board & admin views.
    ok(intake.call("POST", "/hub/agent/v1/requests/1/messages", br#"{"api":"hub-api 3","kind":"comment","text":"Triaged for APP track."}"#).unwrap());
    ok(intake.call("POST", "/hub/agent/v1/requests/1/state", br#"{"api":"hub-api 3","to":"accepted","reason":"UI polish","track":"APP","task":"100003-APP-0400"}"#).unwrap());
    ok(track.call("POST", "/hub/agent/v1/requests/1/state", br#"{"api":"hub-api 3","to":"in-progress","reason":"implementing"}"#).unwrap());
    ok(track.call("POST", "/hub/agent/v1/requests/1/messages", br#"{"api":"hub-api 3","kind":"result","release":"202612300000","text":"Open /hub/ and check light and dark themes."}"#).unwrap());
    // Also accept #2 to confirm security requests never appear on /hub/board even after acceptance.
    ok(intake.call("POST", "/hub/agent/v1/requests/2/state", br#"{"api":"hub-api 3","to":"accepted","reason":"sec","track":"APP","task":"100003-APP-0401"}"#).unwrap());

    let thread_r = browser.plain("GET", "/hub/requests/1", &[("Cookie", session.clone())], b"").unwrap();
    assert_eq!(thread_r.status, 200);
    assert_script_free_csp(&thread_r, "/hub/requests/1");
    let thread_html = thread_r.text();
    assert!(thread_html.contains("Cleaner &lt;hub&gt; sign-in &amp; composer"), "{thread_html}");
    assert!(thread_html.contains("&lt;img src=x onerror=alert(1)&gt;"), "{thread_html}");
    for pill in ["st-in-progress", "kind-improvement", "Intake · SUP", "Track · APP", "msg-result", "release 202612300000"] {
        assert!(thread_html.contains(pill), "missing {pill:?} in {thread_html}");
    }

    let board_r = browser.plain("GET", "/hub/board", &[("Cookie", session)], b"").unwrap();
    assert_eq!(board_r.status, 200);
    assert_script_free_csp(&board_r, "/hub/board");
    let board_html = board_r.text();
    assert!(board_html.contains("Cleaner &lt;hub&gt; sign-in &amp; composer") && board_html.contains("st-in-progress")
        && board_html.contains("kind-improvement") && board_html.contains("Ada &amp; &lt;Co&gt;"), "{board_html}");
    assert!(!board_html.contains("Private security report"), "security request leaked onto board: {board_html}");

    // 6. Admin sign-in code (exact 30-minute CODE_MS) and redesigned admin views.
    let now_ms = clock.load(Ordering::SeqCst) as i64;
    let admin_code_r = admin.call("POST", "/hub/admin/v1/sign-in-code", b"").unwrap();
    assert_eq!(admin_code_r.status, 201);
    let admin_until = admin_code_r.json().get("until_ms").unwrap().as_int().unwrap();
    assert_eq!(admin_until - now_ms, 30 * 60_000);
    let admin_code = admin_code_r.json().get("code").unwrap().as_str().unwrap().to_string();
    let ar = browser.plain("POST", "/hub/admin/sign-in", &[], &form(&[("code", &admin_code)])).unwrap();
    let admin_cookie = ar.header("Set-Cookie").unwrap().split(';').next().unwrap().to_string();
    for path in ["/hub/admin/", "/hub/admin/users", "/hub/admin/requests", "/hub/admin/requests/1", "/hub/admin/settings", "/hub/admin/journal"] {
        let pr = browser.plain("GET", path, &[("Cookie", admin_cookie.clone())], b"").unwrap();
        assert_eq!(pr.status, 200, "{path}");
        assert_script_free_csp(&pr, path);
        assert!(pr.text().contains("Sign out") && pr.text().contains("admin · <strong>maintainer</strong>"), "{path}: {}", pr.text());
    }

    let _ = std::fs::remove_dir_all(&dir);
}
