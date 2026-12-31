//! The hub's pages (docs/hub/README.md, 4.4, 6.4, 10.2; 100003-APP-0400): served as responsive HTML + CSS that works
//! without scripts (`Content-Security-Policy` with zero JavaScript, no external assets), so a phone that is not a MIND
//! machine, or any computer, works cleanly through its browser in light and dark themes. A user signs in with a 30-minute
//! pairing code from one of their devices (`improve pair`), the admin with a 30-minute code made by an admin key
//! (`mindhub admin-code`). Each form carries its session's CSRF token (`t`), and every untrusted string is HTML-escaped
//! (`MC-11.5`).

use crate::api::{self, Context, Shared};
use crate::event::{Author, Decision, Owner};
use crate::http::{Request, Response};
use crate::hub::{self, refuse, Actor, DeviceState, Extra, Item, Refusal};
use crate::util::{self, field, hex, html, sha256};
use improve_proto::form::{Consent, Kind, Message, MessageKind, Request as Form, Verdict, Visibility};
use improve_proto::state::{Role, State, STATES};
use std::time::{Duration, UNIX_EPOCH};

const USER_COOKIE: &str = "hub_session";
const ADMIN_COOKIE: &str = "hub_admin";

const STYLE: &str = r#":root{
--bg:#f4f5f7;--bg-subtle:#eceef2;--card:#ffffff;--card-alt:#f8f9fb;
--fg:#15181e;--muted:#58606e;--line:#d5dae2;--line-strong:#b8c1cf;
--accent:#1a5a8a;--accent-hover:#14476e;--accent-soft:#e7f0f8;--accent-line:#9ec2e0;
--good:#186a3b;--good-soft:#e6f4ec;--good-line:#9fd4b5;
--warn:#8a5308;--warn-soft:#fef4e2;--warn-line:#ebc686;
--bad:#9e2626;--bad-soft:#fceaea;--bad-line:#e6a8a8;
--purple:#56388c;--purple-soft:#f0ebfa;--purple-line:#c5b3e8;
--mono:ui-monospace,"SFMono-Regular",Menlo,Monaco,Consolas,"Liberation Mono",monospace;
--sans:system-ui,-apple-system,"Segoe UI",Roboto,Ubuntu,sans-serif;
--shadow:0 1px 3px rgba(16,24,40,.06),0 1px 2px rgba(16,24,40,.04);
}
@media (prefers-color-scheme: dark){:root{
--bg:#111317;--bg-subtle:#181b21;--card:#1b1f26;--card-alt:#21262f;
--fg:#e7eaf0;--muted:#9aa3b2;--line:#2d333f;--line-strong:#434c5e;
--accent:#72b4e8;--accent-hover:#92c7f0;--accent-soft:#192a3a;--accent-line:#2e5272;
--good:#6fd098;--good-soft:#152b20;--good-line:#27583d;
--warn:#f0b965;--warn-soft:#2d2313;--warn-line:#634a20;
--bad:#f08c8c;--bad-soft:#2f191b;--bad-line:#6b3135;
--purple:#bfa6f2;--purple-soft:#241d35;--purple-line:#4c3b73;
--shadow:0 1px 3px rgba(0,0,0,.35);
color-scheme:dark;
}}
*,*::before,*::after{box-sizing:border-box}
body{background:var(--bg);color:var(--fg);font:15px/1.55 var(--sans);margin:0;padding:0 0 3.5rem;-webkit-text-size-adjust:100%}
a{color:var(--accent);text-decoration:none}
a:hover{text-decoration:underline;color:var(--accent-hover)}
code,pre.mono{font-family:var(--mono);font-size:.88em}
code{background:var(--bg-subtle);border:1px solid var(--line);border-radius:4px;padding:.08rem .32rem}
.topbar{background:var(--card);border-bottom:1px solid var(--line);position:sticky;top:0;z-index:10}
.topbar-inner{max-width:62rem;margin:0 auto;padding:.65rem 16px;display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:.55rem 1rem}
.brand-group{display:flex;flex-wrap:wrap;align-items:center;gap:.45rem .9rem}
.brand{display:inline-flex;align-items:center;gap:.45rem;font-weight:700;font-size:.98rem;color:var(--fg);letter-spacing:-.01em;text-decoration:none}
.brand:hover{text-decoration:none;color:var(--accent)}
.brand-mark{display:inline-flex;align-items:center;justify-content:center;width:1.45rem;height:1.45rem;border-radius:5px;background:var(--accent);color:var(--card);font:700 .78rem/1 var(--mono)}
.brand-tag{font:600 .72rem/1 var(--mono);text-transform:uppercase;letter-spacing:.05em;padding:.2rem .42rem;border-radius:4px;background:var(--purple-soft);color:var(--purple);border:1px solid var(--purple-line)}
nav.topnav{display:flex;flex-wrap:wrap;align-items:center;gap:.25rem}
nav.topnav a{padding:.32rem .62rem;border-radius:6px;color:var(--muted);font-weight:500;font-size:.92rem;text-decoration:none}
nav.topnav a:hover{background:var(--bg-subtle);color:var(--fg);text-decoration:none}
nav.topnav a[aria-current="page"]{background:var(--accent-soft);color:var(--accent);font-weight:600}
.session-bar{display:flex;flex-wrap:wrap;align-items:center;gap:.45rem}
.id-pill{display:inline-flex;flex-wrap:wrap;align-items:center;gap:.35rem;padding:.26rem .62rem;border-radius:999px;background:var(--bg-subtle);border:1px solid var(--line);font-size:.82rem;color:var(--muted)}
.id-pill strong{color:var(--fg);font-weight:600}
main{max-width:62rem;margin:0 auto;padding:1.35rem 16px 0}
.page-head{margin:0 0 1.15rem}
.page-head h1{font-size:1.5rem;line-height:1.25;margin:0 0 .3rem;letter-spacing:-.015em}
.section-head{display:flex;flex-wrap:wrap;align-items:baseline;justify-content:space-between;gap:.4rem;margin:1.75rem 0 .65rem}
.section-head h2,h2{font-size:1.12rem;margin:1.65rem 0 .55rem;letter-spacing:-.01em}
.section-head h2{margin:0}
.meta{color:var(--muted);font-size:.86rem}
.bad{color:var(--bad)}
.card{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:1rem 1.15rem;margin:.65rem 0;box-shadow:var(--shadow)}
.card-subtle{background:var(--card-alt);border:1px solid var(--line);border-radius:10px;padding:.85rem 1rem;margin:.6rem 0}
.callout{border-radius:9px;padding:.75rem 1rem;margin:.65rem 0 1rem;border:1px solid var(--line);background:var(--card-alt);display:grid;gap:.2rem}
.callout-bad{background:var(--bad-soft);border-color:var(--bad-line);color:var(--bad)}
.callout-warn{background:var(--warn-soft);border-color:var(--warn-line);color:var(--warn)}
.callout-info{background:var(--accent-soft);border-color:var(--accent-line);color:var(--fg)}
.auth-grid{display:grid;grid-template-columns:minmax(0,1.05fr) minmax(0,1fr);gap:1.1rem;align-items:start;margin-top:.5rem}
.eyebrow{display:inline-block;font:600 .74rem/1.2 var(--mono);text-transform:uppercase;letter-spacing:.06em;color:var(--accent);margin-bottom:.45rem}
.auth-form{display:grid;gap:.75rem;margin:.9rem 0 .35rem}
.code-input{font:700 1.5rem/1.3 var(--mono);letter-spacing:.22em;text-align:center;text-transform:uppercase;padding:.68rem .8rem;width:100%;border:2px solid var(--line-strong);border-radius:9px;background:var(--card-alt);color:var(--fg)}
.code-input::placeholder{color:var(--muted);opacity:.45;letter-spacing:.18em;font-weight:500}
.code-input:focus{outline:none;border-color:var(--accent);box-shadow:0 0 0 3px var(--accent-soft);background:var(--card)}
.steps{list-style:none;padding:0;margin:.65rem 0 0;display:grid;gap:.75rem;counter-reset:step}
.steps li{display:grid;grid-template-columns:1.75rem minmax(0,1fr);gap:.65rem;align-items:start}
.step-num{display:inline-flex;align-items:center;justify-content:center;width:1.7rem;height:1.7rem;border-radius:999px;background:var(--accent-soft);border:1px solid var(--accent-line);color:var(--accent);font:700 .84rem/1 var(--mono)}
.step-body strong{display:block;font-size:.93rem;margin-bottom:.12rem}
.step-body span{color:var(--muted);font-size:.87rem;display:block}
form{display:grid;gap:.7rem;margin:.6rem 0}
form.inline-form{display:inline;margin:0}
.field-group{display:grid;gap:.38rem;margin:0;border:0;padding:0;min-width:0}
.field-label{font-weight:600;font-size:.93rem;display:flex;flex-wrap:wrap;justify-content:space-between;align-items:baseline;gap:.35rem}
.field-hint{font-weight:400;font-size:.82rem;color:var(--muted)}
input[type="text"],input:not([type]),select,textarea{font:inherit;padding:.5rem .68rem;width:100%;max-width:100%;border:1px solid var(--line-strong);border-radius:7px;background:var(--card);color:var(--fg)}
input:focus,select:focus,textarea:focus{outline:none;border-color:var(--accent);box-shadow:0 0 0 3px var(--accent-soft)}
textarea{min-height:7.5rem;line-height:1.5;resize:vertical}
textarea.prose-area{min-height:10rem;font:14px/1.55 var(--mono)}
.option-grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:.6rem}
.option-grid-2{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:.6rem}
.option-stack{display:grid;gap:.5rem}
label.opt-card{display:grid;grid-template-columns:auto minmax(0,1fr);gap:.55rem;align-items:start;padding:.68rem .8rem;border:1px solid var(--line);border-radius:8px;background:var(--card-alt);cursor:pointer}
label.opt-card:hover{border-color:var(--accent-line)}
label.opt-card:has(input:checked){border-color:var(--accent);background:var(--accent-soft)}
label.opt-card input{margin:.22rem 0 0;accent-color:var(--accent)}
.opt-title{font-weight:600;font-size:.92rem;display:flex;flex-wrap:wrap;align-items:center;gap:.38rem;color:var(--fg)}
.opt-desc{font-size:.82rem;color:var(--muted);margin-top:.14rem;display:block;line-height:1.42}
button,.btn{font:600 .9rem/1.2 var(--sans);padding:.52rem .95rem;border-radius:7px;border:1px solid var(--line-strong);background:var(--card-alt);color:var(--fg);cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:.35rem;justify-self:start;text-decoration:none}
button:hover,.btn:hover{background:var(--bg-subtle);text-decoration:none;color:var(--fg)}
.btn-primary{background:var(--accent);border-color:var(--accent);color:var(--card)}
.btn-primary:hover{background:var(--accent-hover);border-color:var(--accent-hover);color:var(--card)}
.btn-danger{background:var(--bad-soft);border-color:var(--bad-line);color:var(--bad)}
.btn-danger:hover{background:var(--bad);border-color:var(--bad);color:var(--card)}
.btn-ghost{background:transparent;border-color:var(--line);color:var(--muted);padding:.34rem .68rem;font-size:.84rem}
.btn-ghost:hover{color:var(--fg);background:var(--bg-subtle)}
.btn-block{width:100%;justify-self:stretch;padding:.65rem 1rem;font-size:.95rem}
.row{display:flex;flex-wrap:wrap;gap:.55rem;align-items:center}
.composer-footer{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:.65rem 1rem;padding-top:.35rem;border-top:1px solid var(--line)}
.pill-row{display:flex;flex-wrap:wrap;gap:.35rem;align-items:center}
.pill{display:inline-flex;align-items:center;gap:.28rem;font:600 .75rem/1.2 var(--mono);padding:.2rem .5rem;border-radius:999px;border:1px solid var(--line);background:var(--bg-subtle);color:var(--muted);white-space:nowrap}
.st-new,.st-held{background:var(--bg-subtle);border-color:var(--line-strong);color:var(--fg)}
.st-needs-info,.st-awaiting-check,.st-reopened,.pill-warn{background:var(--warn-soft);border-color:var(--warn-line);color:var(--warn)}
.st-accepted,.st-triaged{background:var(--purple-soft);border-color:var(--purple-line);color:var(--purple)}
.st-in-progress,.pill-accent{background:var(--accent-soft);border-color:var(--accent-line);color:var(--accent)}
.st-landed,.st-delivered,.st-verified,.st-done,.st-approved{background:var(--good-soft);border-color:var(--good-line);color:var(--good)}
.st-rejected,.st-revoked,.pill-bad{background:var(--bad-soft);border-color:var(--bad-line);color:var(--bad)}
.st-duplicate,.st-closed-unchecked,.st-deleted,.st-pending{background:var(--bg-subtle);border-color:var(--line);color:var(--muted)}
.kind-fault{background:var(--bad-soft);border-color:var(--bad-line);color:var(--bad)}
.kind-improvement{background:var(--accent-soft);border-color:var(--accent-line);color:var(--accent)}
.kind-capability{background:var(--good-soft);border-color:var(--good-line);color:var(--good)}
.req-list{display:grid;gap:.55rem}
.req-card{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:.85rem 1.05rem;display:grid;gap:.38rem;box-shadow:var(--shadow)}
.req-card:hover{border-color:var(--accent-line)}
.req-top{display:flex;flex-wrap:wrap;align-items:baseline;justify-content:space-between;gap:.4rem .75rem}
.req-title{font-weight:600;font-size:1rem;color:var(--fg)}
.req-title:hover{color:var(--accent)}
pre{white-space:pre-wrap;word-break:break-word;margin:.35rem 0 0;font:14px/1.55 var(--sans)}
.prose-box pre{font:14px/1.6 var(--mono);margin:0}
.thread-list{display:grid;gap:.65rem}
.msg-card{background:var(--card);border:1px solid var(--line);border-left:4px solid var(--line-strong);border-radius:9px;padding:.8rem 1rem;box-shadow:var(--shadow)}
.msg-author{border-left-color:var(--accent)}
.msg-intake{border-left-color:var(--purple)}
.msg-track,.msg-integrator{border-left-color:var(--good)}
.msg-admin{border-left-color:var(--warn)}
.msg-hub{background:var(--card-alt);border-left-color:var(--line);box-shadow:none;padding:.6rem .9rem}
.msg-result{background:var(--good-soft);border-color:var(--good-line);border-left:4px solid var(--good)}
.msg-question,.msg-proposal{border-color:var(--warn-line)}
.msg-head{display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:.35rem .75rem;margin-bottom:.35rem}
.attach-list{margin-top:.5rem;padding-top:.45rem;border-top:1px dashed var(--line);display:grid;gap:.25rem}
.scroll{overflow-x:auto;background:var(--card);border:1px solid var(--line);border-radius:10px;box-shadow:var(--shadow)}
table{border-collapse:collapse;width:100%;font-size:.92rem}
th,td{border-bottom:1px solid var(--line);padding:.6rem .75rem;text-align:left;vertical-align:middle}
th{font-size:.78rem;text-transform:uppercase;letter-spacing:.04em;color:var(--muted);background:var(--card-alt);font-weight:600}
tr:last-child td{border-bottom:0}
.data-grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:.85rem}
@media (max-width:760px){
.auth-grid,.option-grid,.option-grid-2,.data-grid{grid-template-columns:1fr}
.topbar-inner{align-items:flex-start}
th,td{padding:.5rem .55rem;font-size:.86rem}
}"#;

fn when(ms: u64) -> String { httpd::date::rfc3339(UNIX_EPOCH + Duration::from_millis(ms)).replace('T', " ")[..16].to_string() + " UTC" }

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavTab { UserRequests, Board, SignIn, AdminSignIn, AdminDevices, AdminUsers, AdminRequests, AdminSettings, AdminJournal }

fn state_pill(st: State) -> String {
    let n = st.name();
    format!("<span class=\"pill st-{n}\">{n}</span>")
}

fn device_state_pill(st: DeviceState) -> String {
    let n = st.name();
    format!("<span class=\"pill st-{n}\">{n}</span>")
}

fn kind_pill(k: Kind) -> String {
    let n = k.name();
    format!("<span class=\"pill kind-{n}\">{n}</span>")
}

fn nav_link(href: &str, label: &str, active: bool) -> String {
    let cur = if active { " aria-current=\"page\"" } else { "" };
    format!("<a href=\"{href}\"{cur}>{label}</a>")
}

fn user_topbar(active: NavTab, session: Option<(&[u8; 32], &str, &str, i16, u32, u32)>) -> String {
    let mut links = String::new();
    if session.is_some() {
        links += &nav_link("/hub/", "Your requests", active == NavTab::UserRequests);
    } else {
        links += &nav_link("/hub/", "Sign in", active == NavTab::SignIn);
    }
    links += &nav_link("/hub/board", "Public board", active == NavTab::Board);
    links += &nav_link("/hub/admin/", "Admin", active == NavTab::AdminSignIn);
    let right = match session {
        Some((token, user_name, band, trust, requests, messages)) => format!(
            "<div class=session-bar><span class=id-pill><strong>{u}</strong> · {b} (trust {tr}) · {requests} req / {messages} msg left</span>\
<form method=post action=\"/hub/sign-out\" class=inline-form>{h}<button type=submit class=\"btn btn-ghost\">Sign out</button></form></div>",
            u = html(user_name), b = html(band), tr = trust, h = hidden(token),
        ),
        None => "<div class=session-bar><a class=\"btn btn-ghost\" href=\"/hub/v1/board\">Board JSON</a></div>".into(),
    };
    format!("<header class=topbar><div class=topbar-inner><div class=brand-group>\
<a class=brand href=\"/hub/\"><span class=brand-mark>M</span><span>MIND Hub</span></a>\
<nav class=topnav aria-label=\"Primary\">{links}</nav></div>{right}</div></header>")
}

fn admin_topbar(token: &[u8; 32], admin_name: &str, active: NavTab) -> String {
    let links = [
        nav_link("/hub/admin/", "Devices", active == NavTab::AdminDevices),
        nav_link("/hub/admin/users", "Users", active == NavTab::AdminUsers),
        nav_link("/hub/admin/requests", "Requests", active == NavTab::AdminRequests),
        nav_link("/hub/admin/settings", "Settings", active == NavTab::AdminSettings),
        nav_link("/hub/admin/journal", "Journal", active == NavTab::AdminJournal),
        nav_link("/hub/board", "Public board", active == NavTab::Board),
    ].join("");
    format!("<header class=topbar><div class=topbar-inner><div class=brand-group>\
<a class=brand href=\"/hub/admin/\"><span class=brand-mark>M</span><span>MIND Hub</span></a><span class=brand-tag>Admin</span>\
<nav class=topnav aria-label=\"Admin\">{links}</nav></div>\
<div class=session-bar><span class=id-pill>admin · <strong>{n}</strong></span>\
<form method=post action=\"/hub/admin/sign-out\" class=inline-form>{h}<button type=submit class=\"btn btn-ghost\">Sign out</button></form></div></div></header>",
        n = html(admin_name), h = hidden(token))
}

fn page_with_bar(title: &str, bar: &str, body: &str) -> Response {
    Response::html(200, format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
<title>{t} · MIND Hub</title><style>{STYLE}</style></head><body>{bar}<main>{body}</main></body></html>",
        t = html(title),
    ))
}

fn error_page(r: &Refusal, back: &str) -> Response {
    let tab = if back.starts_with("/hub/admin") { NavTab::AdminSignIn } else { NavTab::UserRequests };
    let mut resp = page_with_bar("Refused", &user_topbar(tab, None), &format!(
        "<div class=card><div class=\"callout callout-bad\" role=alert><strong>Request refused ({code})</strong>\
<span>{detail} (<code>{limit}</code>)</span></div><p><a class=btn href=\"{back}\">← Back</a></p></div>",
        code = r.status, detail = html(&r.detail), limit = html(&r.limit), back = html(back),
    ));
    resp.status = r.status;
    resp
}

fn token_of(req: &Request, cookie: &str) -> Option<[u8; 32]> { req.cookie(cookie).and_then(improve_proto::parse_hex32) }

/// The token a session's forms carry, which a page elsewhere cannot know.
fn form_token(token: &[u8; 32]) -> String { let mut b = b"MIND Hub form\0".to_vec(); b.extend_from_slice(token); hex(&sha256(&b)) }

fn hidden(token: &[u8; 32]) -> String { format!("<input type=hidden name=t value=\"{}\">", form_token(token)) }

fn form_fields(req: &Request, token: &[u8; 32]) -> Result<Vec<(String, String)>, Refusal> {
    let text = std::str::from_utf8(&req.body).map_err(|_| refuse(400, "form", "the form is not UTF-8"))?;
    let f = util::fields(text).ok_or_else(|| refuse(400, "form", "the form is not one of the hub's"))?;
    if field(&f, "t") != Some(form_token(token).as_str()) { return Err(refuse(403, "form", "the form is not this session's: open the page again")); }
    Ok(f)
}

fn cookie(name: &str, token: &[u8; 32], path: &str, ms: u64) -> String {
    format!("{name}={}; Path={path}; Max-Age={}; Secure; HttpOnly; SameSite=Strict", hex(token), ms / 1000)
}
fn clear(name: &str, path: &str) -> String { format!("{name}=; Path={path}; Max-Age=0; Secure; HttpOnly; SameSite=Strict") }

fn number(text: &str) -> Option<u64> { (!text.is_empty() && text.len() <= 19 && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().ok()).flatten() }

pub fn handle(s: &mut Shared, req: &Request, cx: &Context) -> Response {
    let path = req.path.trim_end_matches('/');
    if path == "/hub/board" && req.method == "GET" { return board(s, req, cx.now); }
    if path == "/hub/admin" || path.starts_with("/hub/admin/") { return admin(s, req, cx, path.strip_prefix("/hub/admin").unwrap_or("")); }
    if path == "/hub" || path.starts_with("/hub/") { return user(s, req, cx, path.strip_prefix("/hub").unwrap_or("")); }
    if path.is_empty() && req.method == "GET" { return Response::see("/hub/"); }
    api::refusal(&refuse(404, "route", "no such page"))
}

fn user_session_summary<'a>(s: &'a Shared, token: &'a [u8; 32], device: &[u8; 32], now: u64) -> Option<(&'a [u8; 32], &'a str, String, i16, u32, u32)> {
    let d = s.hub.device(device)?;
    let u = s.hub.user(d.user)?;
    let (requests, messages) = s.hub.quotas(device, now);
    let band = u.trust.band().map(|b| format!("band {b}")).unwrap_or_else(|| "read-only".into());
    Some((token, u.display_name.as_str(), band, u.trust.value(), requests, messages))
}

fn board(s: &Shared, req: &Request, now: u64) -> Response {
    let active_user = token_of(req, USER_COOKIE).and_then(|tok| match s.hub.session(&tok, now).map(|x| &x.owner) {
        Some(Owner::User { device, .. }) => Some((tok, *device)),
        _ => None,
    });
    let bar = if let Some((ref tok, ref dev)) = active_user {
        let summary = user_session_summary(s, tok, dev, now);
        user_topbar(NavTab::Board, summary.as_ref().map(|(t, u, b, tr, rq, ms)| (*t, *u, b.as_str(), *tr, *rq, *ms)))
    } else {
        user_topbar(NavTab::Board, None)
    };
    let mut rows = String::new();
    for e in s.hub.board() {
        let rel = e.release.as_deref().map(|r| format!("<code>{}</code>", html(r))).unwrap_or_else(|| "<span class=meta>—</span>".into());
        let from = e.author.as_deref().map(html).unwrap_or_else(|| "<span class=meta>anonymous</span>".into());
        rows += &format!(
            "<tr><td><strong>#{id}</strong></td><td>{title}</td><td>{kind}</td><td><code>{track}</code> <code>{task}</code></td>\
<td>{state}</td><td class=meta>{since}</td><td>{rel}</td><td>{from}</td></tr>",
            id = e.id, title = html(&e.title), kind = kind_pill(e.kind), track = html(&e.track), task = html(&e.task),
            state = state_pill(e.state), since = when(e.since_ms),
        );
    }
    if rows.is_empty() { rows = "<tr><td colspan=8 class=meta>Nothing has become a task yet.</td></tr>".into(); }
    page_with_bar("Public board", &bar, &format!(
        "<div class=page-head><h1>Public board</h1>\
<p class=meta>Requests accepted into track tasks. Private requests and security reports never appear here, and a requester's name is shown only with explicit opt-in · <a href=\"/hub/v1/board\">JSON feed</a></p></div>\
<div class=scroll><table><thead><tr><th>#</th><th>Title</th><th>Kind</th><th>Task</th><th>State</th><th>Since</th><th>Release</th><th>From</th></tr></thead>\
<tbody>{rows}</tbody></table></div>"
    ))
}

// ---- the user's pages ----

fn user(s: &mut Shared, req: &Request, cx: &Context, rest: &str) -> Response {
    let now = cx.now;
    let seg: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    if req.method == "POST" && seg.as_slice() == ["sign-in"] { return sign_in(s, req, cx, false); }
    let Some(token) = token_of(req, USER_COOKIE) else {
        if req.method == "GET" && (seg.is_empty() || seg.as_slice() == ["sign-in"]) { return sign_in_page(false, None); }
        return sign_in_page(false, None);
    };
    let Some(Owner::User { device, .. }) = s.hub.session(&token, now).map(|x| x.owner.clone()) else {
        return sign_in_page(false, None).with("Set-Cookie", clear(USER_COOKIE, "/hub/"));
    };
    let result = match (req.method.as_str(), seg.as_slice()) {
        ("GET", []) => Ok(home(s, &token, &device, now)),
        ("GET", ["sign-in"]) => Ok(Response::see("/hub/")),
        ("GET", ["requests", id]) => number(id).and_then(|id| s.hub.request(id)).filter(|r| !r.deleted && s.hub.device(&device).is_some_and(|d| d.user == r.user)).cloned()
            .map(|r| thread_page(s, &token, &r, ThreadViewer::User { device, now })).ok_or_else(|| refuse(404, "request", "no such request of yours")),
        ("POST", ["sign-out"]) => form_fields(req, &token).and_then(|_| s.commit(s.hub.sign_out(now, &token)))
            .map(|_| Response::see("/hub/").with("Set-Cookie", clear(USER_COOKIE, "/hub/"))),
        ("POST", ["requests"]) => form_fields(req, &token).and_then(|f| file_form(s, now, &device, &f)),
        // The user's data as JSON, a download (design 9).
        ("GET", ["export"]) => s.hub.device(&device).map(|d| d.user).ok_or_else(|| refuse(404, "user", "no such user"))
            .map(|user| Response::json(200, api::export(&s.hub, user, now)).with("Content-Disposition", "attachment; filename=\"mind-hub-export.json\"".into())),
        ("POST", ["requests", id, "delete"]) => {
            let id = number(id).unwrap_or(0);
            form_fields(req, &token).and_then(|_| { let events = s.hub.delete_request(now, &device, id)?; s.commit(events) }).map(|_| Response::see("/hub/"))
        }
        ("POST", ["erase"]) => form_fields(req, &token).and_then(|f| {
            if field(&f, "sure") != Some("yes") { return Err(refuse(400, "sure", "tick the box that says you are sure")); }
            let events = s.hub.erase(now, &device)?;
            s.commit(events)
        }).map(|_| page_with_bar("Deleted", &user_topbar(NavTab::SignIn, None),
            "<div class=card><h1>Your account is deleted</h1><p>Your requests that no track took are gone, your devices are revoked, and your name and contact are erased.</p>\
<p><a class=btn href=\"/hub/board\">View public board</a></p></div>")
            .with("Set-Cookie", clear(USER_COOKIE, "/hub/"))),
        ("POST", ["requests", id, "messages"]) => {
            let id = number(id).unwrap_or(0);
            form_fields(req, &token).and_then(|f| message_form(&f, false)).and_then(|m| {
                let events = s.hub.post(now, &Actor::Device(device), id, &m)?;
                s.commit(events)?;
                Ok(Response::see(&format!("/hub/requests/{id}")))
            })
        }
        _ => Err(refuse(404, "route", "no such page")),
    };
    result.unwrap_or_else(|r| error_page(&r, "/hub/"))
}

fn sign_in_page(admin: bool, error: Option<(u16, &str)>) -> Response {
    let (tab, eyebrow, title, subtitle, action, steps_title, steps_html, note_html) = if admin {
        (
            NavTab::AdminSignIn,
            "Administrator session",
            "Admin sign-in",
            "Open the moderation, device-approval, trust, settings, and journal console with a one-time 8-character admin code valid for 30 minutes.",
            "/hub/admin/sign-in",
            "How to get an admin sign-in code",
            "<ol class=steps>\
<li><span class=step-num>1</span><div class=step-body><strong>Mint a code with your admin key</strong>\
<span>Run <code>mindhub admin-code --key ADMIN.key --hub URL</code> (with <code>--pin HEX</code> or <code>--ca BUNDLE.pem</code>).</span></div></li>\
<li><span class=step-num>2</span><div class=step-body><strong>Enter the 8-character code within 30 minutes</strong>\
<span>Each admin code is valid for <strong>30 minutes</strong> and works <strong>once</strong>.</span></div></li>\
<li><span class=step-num>3</span><div class=step-body><strong>Moderate under an audited 12-hour session</strong>\
<span>Opens a 12-hour <code>SameSite=Strict</code> session; every admin decision is recorded in the journal (<code>MC-10.3</code>).</span></div></li>\
</ol>",
            "<p class=meta>Looking for user requests instead? <a href=\"/hub/\">User sign-in</a> · <a href=\"/hub/board\">Public board</a></p>",
        )
    } else {
        (
            NavTab::SignIn,
            "Browser session",
            "Sign in to MIND Hub",
            "File requests, answer track proposals and questions, and verify delivered releases from any phone or computer using a one-time 30-minute pairing code.",
            "/hub/sign-in",
            "How to get a one-time pairing code",
            "<ol class=steps>\
<li><span class=step-num>1</span><div class=step-body><strong>Generate a code on an approved device</strong>\
<span>On a paired MIND Core machine or host computer, run <code>improve pair</code>.</span></div></li>\
<li><span class=step-num>2</span><div class=step-body><strong>Enter the 8-character code within 30 minutes</strong>\
<span>Type the 8-character code here. It is valid for <strong>30 minutes</strong> and works <strong>once</strong>.</span></div></li>\
<li><span class=step-num>3</span><div class=step-body><strong>Manage requests in this browser</strong>\
<span>Opens a 30-day <code>HttpOnly</code> cookie session tied to that device; revoking the device ends the browser session immediately.</span></div></li>\
</ol>",
            "<p class=meta>First time? Register a device with <code>improve setup</code> and <code>improve register</code>; once approved, <code>improve pair</code> issues browser codes. You can also browse the <a href=\"/hub/board\">public board</a> without signing in.</p>",
        )
    };
    let banner = error.map(|(_, e)| format!(
        "<div class=\"callout callout-bad\" role=alert><strong>Could not sign in</strong><span>{}</span></div>", html(e)
    )).unwrap_or_default();
    let body = format!(
        "{banner}<div class=auth-grid>\
<section class=card><span class=eyebrow>{eyebrow}</span><h1>{title}</h1><p class=meta>{subtitle}</p>\
<form method=post action=\"{action}\" class=auth-form>\
<div class=field-group><label class=field-label for=code-input>One-time 8-character code <span class=field-hint>Valid for 30 minutes · single use</span></label>\
<input id=code-input class=code-input name=code autocomplete=one-time-code autocapitalize=characters spellcheck=false maxlength=8 size=10 placeholder=\"2345ABCD\" required>\
<span class=field-hint>Unambiguous characters (<code>2–9</code>, <code>A–Z</code> without <code>0</code>, <code>1</code>, <code>I</code>, <code>L</code>, <code>O</code>), case-insensitive.</span></div>\
<button type=submit class=\"btn btn-primary btn-block\">Sign in</button></form></section>\
<aside class=card-subtle><h2 style=\"margin-top:0\">{steps_title}</h2>{steps_html}<hr style=\"border:0;border-top:1px solid var(--line);margin:.9rem 0\">{note_html}</aside>\
</div>"
    );
    let mut resp = page_with_bar(title, &user_topbar(tab, None), &body);
    if let Some((status, _)) = error { resp.status = status; }
    resp
}

fn sign_in(s: &mut Shared, req: &Request, cx: &Context, admin: bool) -> Response {
    let f = std::str::from_utf8(&req.body).ok().and_then(util::fields).unwrap_or_default();
    let code = field(&f, "code").unwrap_or("");
    let token = util::random::<32>();
    match s.hub.open_session(cx.now, code, admin, &token, &cx.network) {
        Ok(events) => match s.commit(events) {
            Ok(()) => {
                let (name, path, ms, to) = if admin { (ADMIN_COOKIE, "/hub/admin/", hub::ADMIN_SESSION_MS, "/hub/admin/") } else { (USER_COOKIE, "/hub/", hub::SESSION_MS, "/hub/") };
                Response::see(to).with("Set-Cookie", cookie(name, &token, path, ms))
            }
            Err(r) => error_page(&r, "/hub/"),
        },
        Err(r) => {
            if r.limit == "code" { s.hub.note_failure(&cx.network, cx.now); }
            sign_in_page(admin, Some((r.status, &r.detail)))
        }
    }
}

fn kind_description(k: Kind) -> (&'static str, &'static str) {
    match k {
        Kind::Fault => ("Fault", "Something broken, crashing, regressing, or not meeting its documented behaviour."),
        Kind::Improvement => ("Improvement", "Clearer layout, better workflow, faster path, or polish on an existing feature."),
        Kind::Capability => ("Capability", "A new tool, driver, service, or platform capability MIND Core does not have yet."),
    }
}

fn home(s: &Shared, token: &[u8; 32], device: &[u8; 32], now: u64) -> Response {
    let d = s.hub.device(device).unwrap();
    let u = s.hub.user(d.user).unwrap();
    let (requests, messages) = s.hub.quotas(device, now);
    let band = u.trust.band().map(|b| format!("band {b}")).unwrap_or_else(|| "read-only".into());
    let bar = user_topbar(NavTab::UserRequests, Some((token, &u.display_name, &band, u.trust.value(), requests, messages)));

    let mut list = String::new();
    for r in s.hub.requests().iter().filter(|r| r.user == u.id && !r.deleted).rev() {
        let attention = if r.waits_for_user().0 {
            "<span class=\"pill pill-warn\">a question for you</span>"
        } else if r.waits_for_user().1 {
            "<span class=\"pill pill-warn\">a proposal for you</span>"
        } else if r.state == State::AwaitingCheck {
            "<span class=\"pill pill-accent\">awaits your check</span>"
        } else if r.waits_for_admin() {
            "<span class=pill>waits for the admin</span>"
        } else {
            ""
        };
        let task = match (&r.track, &r.task) {
            (Some(t), Some(k)) => format!(" · <code>{} {}</code>", html(t), html(k)),
            _ => String::new(),
        };
        let sec = if r.form.security { "<span class=\"pill pill-bad\">security</span>" } else { "" };
        list += &format!(
            "<div class=req-card><div class=req-top><a class=req-title href=\"/hub/requests/{id}\">#{id} {t}</a>\
<div class=pill-row>{attention}{kind}{state}{sec}</div></div>\
<div class=meta>{vis} · {st_word} since {since}{task} · {posts} message(s)</div></div>",
            id = r.id, t = html(&r.form.title), kind = kind_pill(r.form.kind), state = state_pill(r.state),
            vis = r.form.visibility.name(), st_word = r.state.name(), since = when(r.since), posts = r.thread.len(),
        );
    }
    let list_section = if list.is_empty() {
        "<div class=card-subtle><p class=meta style=\"margin:0\">No requests filed yet. Use the composer below to submit your first request.</p></div>".into()
    } else {
        format!("<div class=req-list>{list}</div>")
    };

    let kind_cards: String = Kind::ALL.iter().enumerate().map(|(i, k)| {
        let (label, desc) = kind_description(*k);
        let checked = if i == 0 { " checked" } else { "" };
        format!(
            "<label class=opt-card><input type=radio name=kind value={val}{checked}>\
<div><div class=opt-title>{label} {pill}</div><span class=opt-desc>{desc}</span></div></label>",
            val = k.name(), pill = kind_pill(*k),
        )
    }).collect();

    let client_id = hex(&util::random::<12>());
    let h = hidden(token);
    let new_section = if requests > 0 {
        format!(
            "<div class=section-head><h2>A new request</h2><span class=meta>Quota available now: {requests} new request(s) · {messages} message(s)</span></div>\
<section class=card><form method=post action=\"/hub/requests\">{h}<input type=hidden name=client_id value=\"{client_id}\">\
<fieldset class=field-group><legend class=field-label>1. Request kind</legend><div class=option-grid>{kind_cards}</div></fieldset>\
<div class=field-group><label class=field-label for=req-title>2. Summary title <span class=field-hint>Up to 120 characters</span></label>\
<input id=req-title type=text name=title maxlength=120 placeholder=\"Concise summary of the fault, improvement, or capability\" required></div>\
<div class=field-group><label class=field-label for=req-text>3. What happened, or what you want \
<span class=field-hint>Plain text, up to 8 192 bytes — never paste private keys or passwords</span></label>\
<textarea id=req-text class=prose-area name=text maxlength=8192 placeholder=\"Describe what you saw or need, which machine or page you used, and steps to reproduce or verify…\" required></textarea></div>\
<fieldset class=field-group><legend class=field-label>4. Visibility &amp; board attribution</legend>\
<div class=option-grid-2>\
<label class=opt-card><input type=radio name=visibility value=public checked>\
<div><div class=opt-title>Public on <code>/hub/board</code></div>\
<span class=opt-desc>Shown on the public board once accepted as a task, without your name unless you tick attribution below.</span></div></label>\
<label class=opt-card><input type=radio name=visibility value=private>\
<div><div class=opt-title>Private</div>\
<span class=opt-desc>Visible only to your devices, intake, the assigned track, and the hub admin; never listed on <code>/hub/board</code>.</span></div></label>\
</div>\
<div class=option-stack style=\"margin-top:.35rem\">\
<label class=opt-card><input type=checkbox name=security value=yes>\
<div><div class=opt-title>Security vulnerability report <span class=\"pill pill-bad\">private always</span></div>\
<span class=opt-desc>Forces private visibility, never appears on <code>/hub/board</code> or in public issues, and routes privately under <code>SECURITY.md</code>.</span></div></label>\
<label class=opt-card><input type=checkbox name=named value=yes>\
<div><div class=opt-title>Show my display name on <code>/hub/board</code></div>\
<span class=opt-desc>Displays <strong>{user_name}</strong> beside the entry once accepted as a public task (cleared automatically if you delete your account).</span></div></label>\
</div></fieldset>\
<div class=composer-footer><button type=submit class=\"btn btn-primary\">Submit request</button>\
<span class=meta>Submitting uses 1 of {requests} daily request token(s) ({band}, trust {trust}). File attachments are sent via a device's <code>improve</code> CLI.</span></div>\
</form></section>",
            user_name = html(&u.display_name), trust = u.trust.value(),
        )
    } else {
        format!(
            "<h2>A new request</h2><div class=\"callout callout-info\">\
<strong>No new request quota remaining right now</strong>\
<span class=meta>Your account ({band}, trust {trust}) has 0 new requests and {messages} message(s) left in the current daily window. You can still answer open questions on existing threads.</span></div>",
            trust = u.trust.value(),
        )
    };

    page_with_bar("My requests", &bar, &format!(
        "<div class=page-head><h1>{name}'s requests</h1>\
<p class=meta>Signed in through device <strong>{dev}</strong> · trust {trust} ({band}) · {requests} new requests and {messages} messages left now</p></div>\
{list_section}{new_section}\
<h2>Your data &amp; account</h2>\
<div class=data-grid>\
<div class=card><h3 style=\"margin:0 0 .35rem;font-size:1rem\">Export portable JSON</h3>\
<p class=meta>Download every record MIND Hub keeps for your account, devices, trust history, and request threads.</p>\
<p style=\"margin:.6rem 0 0\"><a class=btn href=\"/hub/export\">Export JSON</a></p></div>\
<div class=card><h3 style=\"margin:0 0 .35rem;font-size:1rem\">Delete account</h3>\
<p class=meta>Deletes unaccepted requests, revokes all your devices, and erases your display name and contact. Accepted tasks stay on record without your name.</p>\
<form method=post action=\"/hub/erase\">{h}<label class=row><input type=checkbox name=sure value=yes required> <span>I am sure I want to erase my account</span></label>\
<button type=submit class=\"btn btn-danger\">Delete my account</button></form></div>\
</div>",
        name = html(&u.display_name), dev = html(&d.name), trust = u.trust.value(),
    ))
}

fn file_form(s: &mut Shared, now: u64, device: &[u8; 32], f: &[(String, String)]) -> Result<Response, Refusal> {
    let get = |k: &str| field(f, k).unwrap_or("");
    let form = Form {
        client_id: get("client_id").into(),
        kind: Kind::from_name(get("kind")).ok_or_else(|| refuse(400, "kind", "kind is one of fault, improvement, capability"))?,
        title: get("title").trim().into(),
        text: util::lines(get("text")),
        visibility: if get("visibility") == "private" { Visibility::Private } else { Visibility::Public },
        security: get("security") == "yes",
        named: get("named") == "yes",
        attachments: Vec::new(),
    };
    let form = Form { visibility: if form.security { Visibility::Private } else { form.visibility }, ..form };
    match s.hub.file(now, device, &form) {
        Ok((events, id, _)) => { s.commit(events)?; Ok(Response::see(&format!("/hub/requests/{id}"))) }
        Err(r) if r.status == 409 => Err(Refusal { detail: format!("{} — see request {}", r.detail, r.earlier.unwrap_or(0)), ..r }),
        Err(r) => Err(r),
    }
}

/// A message from a form: a comment, an answer to a question or a proposal, a verdict; or, for the admin, a comment or a
/// question.
fn message_form(f: &[(String, String)], admin: bool) -> Result<Message, Refusal> {
    let get = |k: &str| field(f, k).unwrap_or("");
    let kind = MessageKind::from_name(get("kind")).ok_or_else(|| refuse(400, "kind", "no such kind of message"))?;
    let allowed = if admin { matches!(kind, MessageKind::Comment | MessageKind::Question) } else { matches!(kind, MessageKind::Comment | MessageKind::Answer | MessageKind::Verdict) };
    if !allowed { return Err(refuse(403, "kind", format!("no {} from this page", kind.name()))); }
    let answers = (kind == MessageKind::Answer).then(|| number(get("answers")).and_then(|n| u32::try_from(n).ok())).flatten();
    let verdict = (kind == MessageKind::Verdict).then(|| Verdict::from_name(get("verdict"))).flatten();
    let release = (kind == MessageKind::Verdict).then(|| get("release").trim().to_string()).filter(|r| !r.is_empty());
    let consent = (kind == MessageKind::Answer).then(|| Consent::from_name(get("consent"))).flatten();
    let m = Message { kind, text: util::lines(get("text")), answers, consent, verdict, release, attachments: Vec::new() };
    m.check().map_err(|e| refuse(400, "message", format!("the message is not complete: {e:?}")))?;
    Ok(m)
}

// A proposal's answer in words.
fn consent_word(c: Consent) -> &'static str { match c { Consent::Accept => "accepted", Consent::Correct => "corrected", Consent::Decline => "declined" } }

fn author_badge(s: &Shared, author: &Author) -> (&'static str, String) {
    match author {
        Author::User => ("msg-author", "<span class=\"pill pill-accent\">Author</span>".into()),
        Author::Admin(name) => ("msg-admin", format!("<span class=\"pill pill-warn\">Admin · {}</span>", html(name))),
        Author::Hub => ("msg-hub", "<span class=pill>Hub</span>".into()),
        Author::Agent { track, .. } => {
            let role = s.hub.keys.agents.iter().find(|(k, a)| hub::agent_author(k, &a.track) == *author).map(|(_, a)| a.role);
            match role {
                Some(Role::Intake) => ("msg-intake", format!("<span class=\"pill st-accepted\">Intake · {}</span>", html(track))),
                Some(Role::Integrator) => ("msg-integrator", format!("<span class=\"pill st-landed\">Integrator · {}</span>", html(track))),
                Some(_) => ("msg-track", format!("<span class=\"pill st-delivered\">Track · {}</span>", html(track))),
                None if track == "SUP" => ("msg-intake", format!("<span class=\"pill st-accepted\">Intake · {}</span>", html(track))),
                None => ("msg-track", format!("<span class=\"pill st-delivered\">Track · {}</span>", html(track))),
            }
        }
    }
}

fn thread_html(s: &Shared, r: &Item, admin: bool) -> String {
    let mut out = String::from("<div class=thread-list>");
    for p in &r.thread {
        let mut files = String::new();
        for (k, (a, got)) in p.message.attachments.iter().zip(&p.received).enumerate() {
            let link = match (*got, admin) {
                (true, true) => format!(" · <a href=\"/hub/admin/requests/{}/messages/{}/attachments/{k}\">download</a>", r.id, p.n),
                (false, _) => " · not received".into(),
                _ => String::new(),
            };
            files += &format!("<div class=meta>attachment: <code>{}</code> · {} · {} bytes{link}</div>", a.kind.name(), html(&a.name), a.size);
        }
        if !files.is_empty() { files = format!("<div class=attach-list>{files}</div>"); }
        let extra = match p.message.kind {
            MessageKind::Answer => format!(" to #{}{}", p.message.answers.unwrap_or(0), p.message.consent.map(|c| format!(": {}", consent_word(c))).unwrap_or_default()),
            MessageKind::Verdict => format!(": {} on {}", p.message.verdict.map(Verdict::name).unwrap_or(""), html(p.message.release.as_deref().unwrap_or(""))),
            MessageKind::Question | MessageKind::Proposal if !p.answered => " · not answered yet".into(),
            MessageKind::Proposal => format!(" · {} by its user", r.consent_to(p.n).map(consent_word).unwrap_or("answered")),
            MessageKind::Result => p.message.release.as_deref().map(|rel| format!(" · release {}", html(rel))).unwrap_or_default(),
            _ => String::new(),
        };
        let (role_cls, badge) = author_badge(s, &p.author);
        let kind_cls = match p.message.kind {
            MessageKind::Result => " msg-result",
            MessageKind::Question if !p.answered => " msg-question",
            MessageKind::Proposal if !p.answered => " msg-proposal",
            _ => "",
        };
        let kind_badge = match p.message.kind {
            MessageKind::Result => "<span class=\"pill st-verified\">result</span> ",
            MessageKind::Proposal => "<span class=\"pill pill-warn\">proposal</span> ",
            MessageKind::Question => "<span class=\"pill pill-warn\">question</span> ",
            MessageKind::Verdict => "<span class=\"pill pill-accent\">verdict</span> ",
            _ => "",
        };
        out += &format!(
            "<article class=\"msg-card {role_cls}{kind_cls}\" id=m{n}><div class=msg-head>\
<div class=pill-row>{badge}{kind_badge}<span class=meta>#{n} · {k}{extra} · {a}</span></div>\
<span class=meta>{t}</span></div><pre>{x}</pre>{files}</article>",
            n = p.n, k = p.message.kind.name(), a = html(&p.author.text()), t = when(p.at), x = html(&p.message.text),
        );
    }
    out += "</div>";
    out
}

enum ThreadViewer<'a> {
    User { device: [u8; 32], now: u64 },
    Admin { name: &'a str },
}

fn thread_page(s: &Shared, token: &[u8; 32], r: &Item, viewer: ThreadViewer<'_>) -> Response {
    let admin = matches!(viewer, ThreadViewer::Admin { .. });
    let base = if admin { "/hub/admin" } else { "/hub" };
    let h = hidden(token);
    let task_pill = match (&r.track, &r.task) {
        (Some(t), Some(k)) => format!("<span class=pill>{} <code>{}</code></span>", html(t), html(k)),
        _ => String::new(),
    };
    let release_pill = r.release.as_deref().map(|v| format!("<span class=\"pill st-delivered\">release {}</span>", html(v))).unwrap_or_default();
    let sec_pill = if r.form.security { "<span class=\"pill pill-bad\">security · private</span>" } else { "" };
    let mut forms = String::new();
    if admin {
        let states: String = STATES.iter().filter(|st| improve_proto::state::allowed(r.state, **st, Role::Admin))
            .map(|st| format!("<option>{}</option>", st.name())).collect();
        if !states.is_empty() {
            forms += &format!(
                "<section class=card><h2>Move it</h2><form method=post action=\"{base}/requests/{id}/state\">{h}\
<div class=option-grid-2><label class=field-group><span class=field-label>To state</span><select name=to>{states}</select></label>\
<label class=field-group><span class=field-label>Reason <span class=field-hint>Up to 200 chars</span></span><input type=text name=reason maxlength=200 required></label></div>\
<div class=option-grid><label class=field-group><span class=field-label>Track</span><input type=text name=track maxlength=3 placeholder=\"APP\"></label>\
<label class=field-group><span class=field-label>Task</span><input type=text name=task maxlength=24 placeholder=\"NNN-TRK-MMMM\"></label>\
<label class=field-group><span class=field-label>Duplicate of #</span><input type=text name=duplicate_of placeholder=\"12\"></label></div>\
<div class=row><label class=row><input type=checkbox name=not_a_request value=yes> <span>not a request (trust −16)</span></label>\
<label class=row><input type=checkbox name=spam value=yes> <span>spam (trust −256)</span></label></div>\
<button type=submit class=\"btn btn-primary\">Move</button></form></section>",
                id = r.id,
            );
        }
        if r.waits_for_admin() {
            forms += &format!(
                "<section class=card><h2>Flagged: {why}</h2>\
<p class=meta>It seems to ask for a credential, a key or authority, so no agent reads it until you clear it.</p>\
<form method=post action=\"{base}/requests/{id}/clear\">{h}\
<label class=field-group><span class=field-label>Reason</span><input type=text name=reason maxlength=200 required></label>\
<button type=submit class=\"btn btn-primary\">Clear the flag</button></form></section>",
                id = r.id, why = html(&r.flags.join(", ")),
            );
        }
        forms += &format!(
            "<section class=card><h2>Write</h2><form method=post action=\"{base}/requests/{id}/messages\">{h}\
<label class=field-group><span class=field-label>Message kind</span><select name=kind><option>comment</option><option>question</option></select></label>\
<label class=field-group><span class=field-label>Text <span class=field-hint>Up to 8 192 bytes</span></span><textarea name=text maxlength=8192 required></textarea></label>\
<button type=submit class=\"btn btn-primary\">Post</button></form></section>",
            id = r.id,
        );
        if !r.form.attachments.is_empty() {
            let mut att = String::new();
            for (n, (a, got)) in r.form.attachments.iter().zip(&r.received).enumerate() {
                let link = if *got { format!("<a href=\"/hub/admin/requests/{}/attachments/{n}\">download</a>", r.id) } else { "not received".into() };
                att += &format!("<div class=card-subtle><code>{}</code> · {} · {} bytes · {link}</div>", a.kind.name(), html(&a.name), a.size);
            }
            forms += &format!("<section class=card><h2>Attachments</h2>{att}</section>");
        }
    } else if !r.state.closed() || r.state == State::ClosedUnchecked {
        let open: Vec<u32> = r.thread.iter().filter(|p| p.message.kind == MessageKind::Question && !p.answered).map(|p| p.n).collect();
        for q in &open {
            forms += &format!(
                "<section class=card><h2>Answer question #{q}</h2>\
<form method=post action=\"{base}/requests/{id}/messages\">{h}<input type=hidden name=kind value=answer>\
<input type=hidden name=answers value={q}>\
<label class=field-group><span class=field-label>Your answer <span class=field-hint>Does not count against daily message quota</span></span>\
<textarea name=text maxlength=8192 required></textarea></label>\
<button type=submit class=\"btn btn-primary\">Answer</button></form></section>",
                id = r.id,
            );
        }
        // A proposal: accepted, corrected with the text, or declined (hub-api 3, 100003-APP-0155).
        for p in r.thread.iter().filter(|p| p.message.kind == MessageKind::Proposal && !p.answered) {
            forms += &format!(
                "<section class=card><h2>Proposal #{q}</h2>\
<p class=meta>What the agent understood and will do: accept it, correct it, or decline it.</p>\
<form method=post action=\"{base}/requests/{id}/messages\">{h}<input type=hidden name=kind value=answer><input type=hidden name=answers value={q}>\
<label class=field-group><span class=field-label>Your words <span class=field-hint>Required for a correction or refusal; optional when accepting</span></span>\
<textarea name=text maxlength=8192></textarea></label>\
<div class=row><button type=submit class=\"btn btn-primary\" name=consent value=accept>Accept</button>\
<button type=submit class=btn name=consent value=correct>Correct</button>\
<button type=submit class=\"btn btn-danger\" name=consent value=decline>Decline</button></div></form></section>",
                q = p.n, id = r.id,
            );
        }
        if matches!(r.state, State::AwaitingCheck | State::ClosedUnchecked) {
            let works = if r.state == State::AwaitingCheck { "<option value=works>works</option>" } else { "" };
            forms += &format!(
                "<section class=card><h2>Your check</h2>\
<p class=meta>Follow the result's steps on your machine, then say what you saw.</p>\
<form method=post action=\"{base}/requests/{id}/messages\">{h}<input type=hidden name=kind value=verdict>\
<div class=option-grid-2><label class=field-group><span class=field-label>Verdict</span>\
<select name=verdict>{works}<option value=partly>partly</option><option value=does-not-work>does not work</option></select></label>\
<label class=field-group><span class=field-label>Checked on release</span>\
<input type=text name=release maxlength=32 value=\"{rel}\" required></label></div>\
<label class=field-group><span class=field-label>What you saw</span><textarea name=text maxlength=8192 required></textarea></label>\
<button type=submit class=\"btn btn-primary\">Send the verdict</button></form></section>",
                id = r.id, rel = html(r.release.as_deref().unwrap_or("")),
            );
        }
        if !r.state.closed() {
            forms += &format!(
                "<section class=card><h2>Comment</h2>\
<form method=post action=\"{base}/requests/{id}/messages\">{h}<input type=hidden name=kind value=comment>\
<label class=field-group><span class=field-label>Add a comment <span class=field-hint>Plain text, up to 8 192 bytes</span></span>\
<textarea name=text maxlength=8192 required></textarea></label>\
<button type=submit class=\"btn btn-primary\">Post</button></form></section>",
                id = r.id,
            );
        }
        if r.deletable() {
            forms += &format!(
                "<section class=card-subtle><h2>Delete it</h2>\
<form method=post action=\"{base}/requests/{id}/delete\">{h}\
<p class=meta style=\"margin:0\">No track took this request yet: deleting removes it and its thread from the hub.</p>\
<button type=submit class=\"btn btn-danger\">Delete this request</button></form></section>",
                id = r.id,
            );
        }
    }
    let mut who = if admin { format!(" · user #{} · device <code>{}</code>", r.user, &hex(&r.device)[..16]) } else { String::new() };
    if r.deleted { who += " · deleted by its user"; }
    if r.form.named { who += " · named on the board"; }
    let (bar, back_href, back_label) = match viewer {
        ThreadViewer::Admin { name } => (admin_topbar(token, name, NavTab::AdminRequests), "/hub/admin/requests", "← All requests"),
        ThreadViewer::User { device, now } => {
            let summary = user_session_summary(s, token, &device, now);
            (
                user_topbar(NavTab::UserRequests, summary.as_ref().map(|(t, u, b, tr, rq, ms)| (*t, *u, b.as_str(), *tr, *rq, *ms))),
                "/hub/",
                "← Your requests",
            )
        }
    };
    page_with_bar(&format!("Request {}", r.id), &bar, &format!(
        "<p style=\"margin:0 0 .65rem\"><a href=\"{back_href}\">{back_label}</a></p>\
<div class=card><div class=page-head style=\"margin-bottom:.75rem\"><h1>#{id} {t}</h1>\
<div class=pill-row style=\"margin:.45rem 0\">{state_p}{kind_p}<span class=pill>{v}</span>{sec_pill}{task_pill}{release_pill}</div>\
<p class=meta style=\"margin:.3rem 0 0\">{k} · {v}{sec} · {st} since {since}{who}</p></div>\
<div class=\"card-subtle prose-box\" style=\"margin:0\"><pre>{text}</pre></div></div>\
<h2>The thread</h2>{thread}{forms}",
        id = r.id, t = html(&r.form.title), state_p = state_pill(r.state), kind_p = kind_pill(r.form.kind),
        k = r.form.kind.name(), v = r.form.visibility.name(), sec = if r.form.security { " · security" } else { "" },
        st = r.state.name(), since = when(r.since), text = html(&r.form.text), thread = thread_html(s, r, admin),
    ))
}

// ---- the admin pages ----

fn admin(s: &mut Shared, req: &Request, cx: &Context, rest: &str) -> Response {
    let now = cx.now;
    let seg: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
    if req.method == "POST" && seg.as_slice() == ["sign-in"] { return sign_in(s, req, cx, true); }
    let Some(token) = token_of(req, ADMIN_COOKIE) else { return sign_in_page(true, None) };
    let name = match s.hub.session(&token, now).map(|x| x.owner.clone()) {
        Some(Owner::Admin(name)) if s.hub.keys.admins.values().any(|n| *n == name) => name,
        _ => return sign_in_page(true, None).with("Set-Cookie", clear(ADMIN_COOKIE, "/hub/admin/")),
    };
    let back = "/hub/admin/";
    let result = (|| -> Result<Response, Refusal> {
        match (req.method.as_str(), seg.as_slice()) {
            ("GET", []) => Ok(admin_home(s, &token, &name)),
            ("GET", ["sign-in"]) => Ok(Response::see("/hub/admin/")),
            ("GET", ["users"]) => Ok(admin_users(s, &token, &name)),
            ("GET", ["requests"]) => Ok(admin_requests(s, &token, &name)),
            ("GET", ["requests", id]) => {
                let r = number(id).and_then(|id| s.hub.request(id)).cloned().ok_or_else(|| refuse(404, "request", "no such request"))?;
                Ok(thread_page(s, &token, &r, ThreadViewer::Admin { name: &name }))
            }
            ("GET", ["requests", _, "attachments", _]) | ("GET", ["requests", _, "messages", _, "attachments", _]) => api::admin_call(s, req, now, &name, rest.trim_start_matches('/')),
            ("GET", ["settings"]) => Ok(admin_settings(s, &token, &name)),
            ("GET", ["journal"]) => admin_journal(s, req, &token, &name),
            ("POST", rest_seg) => {
                let f = form_fields(req, &token)?;
                let get = |k: &str| field(&f, k).unwrap_or("").to_string();
                let device = |id: &str| improve_proto::parse_hex32(id).ok_or_else(|| refuse(404, "device", "no such device"));
                let (events, to) = match rest_seg {
                    ["sign-out"] => (s.hub.sign_out(now, &token), "/hub/admin/".to_string()),
                    ["devices", id, "decision"] => {
                        let d = Decision::from_name(&get("decision")).ok_or_else(|| refuse(400, "decision", "approve, ask or reject"))?;
                        (s.hub.decide(now, &name, &device(id)?, d, &util::lines(&get("text")))?, back.into())
                    }
                    ["devices", id, "revoke"] => (s.hub.revoke(now, &Actor::Admin(name.clone()), &device(id)?)?, back.into()),
                    ["users", id, "trust"] => {
                        let to = get("trust").trim().parse::<i16>().map_err(|_| refuse(400, "trust", "a trust is from -1023 to 1023"))?;
                        (s.hub.set_trust(now, &name, number(id).unwrap_or(0), to, get("reason").trim())?, "/hub/admin/users".into())
                    }
                    ["requests", id, "state"] => {
                        let id = number(id).unwrap_or(0);
                        let to = State::from_name(&get("to")).ok_or_else(|| refuse(400, "to", "to names no state"))?;
                        let opt = |k: &str| Some(get(k).trim().to_string()).filter(|v| !v.is_empty());
                        let extra = Extra { track: opt("track"), task: opt("task"), duplicate_of: opt("duplicate_of").and_then(|v| number(&v)),
                                            not_a_request: get("not_a_request") == "yes", spam: get("spam") == "yes" };
                        (s.hub.move_request(now, &Actor::Admin(name.clone()), id, to, get("reason").trim(), &extra)?, format!("/hub/admin/requests/{id}"))
                    }
                    ["requests", id, "clear"] => {
                        let id = number(id).unwrap_or(0);
                        (s.hub.clear_flag(now, &name, id, get("reason").trim())?, format!("/hub/admin/requests/{id}"))
                    }
                    ["requests", id, "messages"] => {
                        let id = number(id).unwrap_or(0);
                        (s.hub.post(now, &Actor::Admin(name.clone()), id, &message_form(&f, true)?)?, format!("/hub/admin/requests/{id}"))
                    }
                    ["delivered"] => {
                        let ids = get("requests").split(|c: char| c == ',' || c.is_whitespace()).filter(|x| !x.is_empty())
                            .map(|x| number(x).ok_or_else(|| refuse(400, "requests", "request numbers"))).collect::<Result<Vec<_>, _>>()?;
                        (s.hub.delivered(now, &name, get("release").trim(), &ids)?, "/hub/admin/requests".into())
                    }
                    ["settings"] => (s.hub.set_setting(now, &name, &get("name"), get("value").trim())?, "/hub/admin/settings".into()),
                    _ => return Err(refuse(404, "route", "no such page")),
                };
                s.commit(events)?;
                let resp = Response::see(&to);
                Ok(if rest_seg == ["sign-out"] { resp.with("Set-Cookie", clear(ADMIN_COOKIE, "/hub/admin/")) } else { resp })
            }
            _ => Err(refuse(404, "route", "no such page")),
        }
    })();
    result.unwrap_or_else(|r| error_page(&r, back))
}

fn notes_html(d: &hub::Device) -> String {
    d.notes.iter().map(|n| format!("<div class=card-subtle><div class=meta>{} · {} · {}</div><pre>{}</pre></div>", n.kind, html(&n.from.text()), when(n.at), html(&n.text))).collect()
}

fn admin_home(s: &Shared, token: &[u8; 32], name: &str) -> Response {
    let h = hidden(token);
    let mut pending = String::new();
    let mut list: Vec<&hub::Device> = s.hub.devices().collect();
    list.sort_by_key(|d| d.at);
    for d in list.iter().filter(|d| d.state == DeviceState::Pending) {
        let u = s.hub.user(d.user).unwrap();
        let held: String = s.hub.requests().iter().filter(|r| r.device == d.id && r.state == State::Held)
            .map(|r| format!("<div class=card-subtle>held request: <a href=\"/hub/admin/requests/{id}\">#{id} {t}</a></div>", id = r.id, t = html(&r.form.title))).collect();
        pending += &format!(
            "<div class=card><div class=req-top><strong>{dn}</strong>{st}</div>\
<div class=meta>{k} · {p} {v} · user <strong>{un}</strong> (#{uid}) · network <code>{net}</code> · {at}{contact}</div>\
<div class=meta>device <code>{id}</code></div>{notes}{held}\
<form method=post action=\"/hub/admin/devices/{id}/decision\">{h}\
<div class=option-grid>\
<label class=opt-card><input type=radio name=decision value=approve checked><div><div class=opt-title>Approve</div><span class=opt-desc>Admit device and release any held request.</span></div></label>\
<label class=opt-card><input type=radio name=decision value=ask><div><div class=opt-title>Ask</div><span class=opt-desc>Keep pending and ask a registration question.</span></div></label>\
<label class=opt-card><input type=radio name=decision value=reject><div><div class=opt-title>Reject</div><span class=opt-desc>Refuse key and drop any held request.</span></div></label>\
</div>\
<textarea name=text maxlength=8192 required placeholder=\"The welcome, the question or the reason, which the user sees\"></textarea>\
<button type=submit class=\"btn btn-primary\">Send decision</button></form></div>",
            dn = html(&d.name), st = device_state_pill(d.state), k = d.kind.name(), p = html(&d.platform), v = html(&d.version),
            un = html(&u.display_name), uid = u.id, net = html(&d.network), at = when(d.at),
            contact = d.contact.as_deref().map(|c| format!(" · {}", html(c))).unwrap_or_default(), id = hex(&d.id), notes = notes_html(d),
        );
    }
    if pending.is_empty() { pending = "<div class=card-subtle><p class=meta style=\"margin:0\">No device waits for a decision.</p></div>".into(); }
    let mut others = String::new();
    for d in list.iter().filter(|d| d.state != DeviceState::Pending).rev() {
        let revoke = if d.state == DeviceState::Approved {
            format!("<form method=post action=\"/hub/admin/devices/{}/revoke\" class=inline-form>{h}<button type=submit class=\"btn btn-danger\">Revoke</button></form>", hex(&d.id))
        } else { String::new() };
        others += &format!("<tr><td><strong>{}</strong></td><td>{}</td><td>#{}</td><td><code>{}</code></td><td class=meta>{}</td><td>{revoke}</td></tr>",
                           html(&d.name), device_state_pill(d.state), d.user, html(&d.version), when(d.at));
    }
    if others.is_empty() { others = "<tr><td colspan=6 class=meta>No decided devices yet.</td></tr>".into(); }
    page_with_bar("Admin · Devices", &admin_topbar(token, name, NavTab::AdminDevices), &format!(
        "<div class=page-head><h1>Devices</h1><p class=meta>Signed in as <strong>{n}</strong> · review pending registrations and manage active keys.</p></div>\
<h2>Waiting for a decision</h2>{pending}<h2>Decided</h2>\
<div class=scroll><table><thead><tr><th>Name</th><th>State</th><th>User</th><th>Version</th><th>Registered</th><th>Action</th></tr></thead>\
<tbody>{others}</tbody></table></div>",
        n = html(name),
    ))
}

fn admin_users(s: &Shared, token: &[u8; 32], admin_name: &str) -> Response {
    let h = hidden(token);
    let mut out = String::new();
    for u in s.hub.users().iter().rev() {
        let band = u.trust.band().map(|b| format!("band {b}")).unwrap_or_else(|| if u.trust.value() == -1023 { "banned".into() } else { "read-only".into() });
        let history: String = u.history.iter().rev().map(|c| format!("<div class=meta>{} · {} → {} · {} · {}</div>", when(c.at), c.from, c.to, html(&c.reason), html(&c.author.text()))).collect();
        out += &format!(
            "<div class=card><div class=req-top><strong>#{id} {n}</strong>\
<div class=pill-row><span class=pill>trust {t} ({band})</span><span class=pill>{d} device(s)</span></div></div>\
{history}<form method=post action=\"/hub/admin/users/{id}/trust\">{h}\
<div class=option-grid-2><label class=field-group><span class=field-label>Trust (−1023 … 1023)</span><input type=text name=trust value={t}></label>\
<label class=field-group><span class=field-label>Reason</span><input type=text name=reason maxlength=200 required></label></div>\
<button type=submit class=\"btn btn-primary\">Set trust</button></form></div>",
            id = u.id, n = html(&u.display_name), t = u.trust.value(), d = u.devices.len(),
        );
    }
    if out.is_empty() { out = "<div class=card-subtle><p class=meta style=\"margin:0\">No users yet.</p></div>".into(); }
    page_with_bar("Admin · Users", &admin_topbar(token, admin_name, NavTab::AdminUsers), &format!(
        "<div class=page-head><h1>Users and their trust</h1>\
<p class=meta>−1023 bans; a negative trust is read-only; the hub moves trust automatically only within −256 … 512.</p></div>{out}"
    ))
}

fn admin_requests(s: &Shared, token: &[u8; 32], admin_name: &str) -> Response {
    let mut rows = String::new();
    for r in s.hub.requests().iter().rev() {
        let st = if r.deleted {
            "<span class=\"pill st-deleted\">deleted</span>".to_string()
        } else if r.waits_for_admin() {
            format!("{} <span class=\"pill pill-bad\">flagged</span>", state_pill(r.state))
        } else {
            state_pill(r.state)
        };
        let sec = if r.form.security { " <span class=\"pill pill-bad\">security</span>" } else { "" };
        let task = r.task.as_deref().map(|k| format!("<code>{}</code>", html(k))).unwrap_or_else(|| "<span class=meta>—</span>".into());
        rows += &format!(
            "<tr><td><a href=\"/hub/admin/requests/{id}\"><strong>#{id}</strong></a></td>\
<td><a href=\"/hub/admin/requests/{id}\">{t}</a></td><td>{st}</td><td>{k}</td><td>{v}{sec}</td><td>#{u}</td><td>{task}</td><td class=meta>{since}</td></tr>",
            id = r.id, t = html(&r.form.title), k = kind_pill(r.form.kind), v = r.form.visibility.name(),
            u = r.user, since = when(r.since),
        );
    }
    if rows.is_empty() { rows = "<tr><td colspan=8 class=meta>No requests yet.</td></tr>".into(); }
    page_with_bar("Admin · Requests", &admin_topbar(token, admin_name, NavTab::AdminRequests), &format!(
        "<div class=page-head><h1>Requests</h1><p class=meta>Open any request to moderate state transitions, clear credential flags, or post questions.</p></div>\
<div class=scroll><table><thead><tr><th>#</th><th>Title</th><th>State</th><th>Kind</th><th>Visibility</th><th>User</th><th>Task</th><th>Since</th></tr></thead>\
<tbody>{rows}</tbody></table></div>"
    ))
}

fn admin_settings(s: &Shared, token: &[u8; 32], admin_name: &str) -> Response {
    let h = hidden(token);
    let mut out = String::from("<div class=card>");
    for name in hub::Settings::NAMES {
        out += &format!(
            "<form method=post action=\"/hub/admin/settings\">{h}<input type=hidden name=name value=\"{name}\">\
<div class=row><label class=row style=\"flex:1;min-width:14rem\"><code>{name}</code> \
<input type=text name=value value=\"{v}\" style=\"max-width:14rem\"></label><button type=submit class=btn>Set</button></div></form>",
            v = html(&s.hub.settings.get(name).unwrap()),
        );
    }
    out += "</div>";
    out += &format!(
        "<section class=card><h2 style=\"margin-top:0\">Mark landed requests delivered in a release</h2>\
<form method=post action=\"/hub/admin/delivered\">{h}\
<div class=option-grid-2><label class=field-group><span class=field-label>Release</span><input type=text name=release maxlength=32 required></label>\
<label class=field-group><span class=field-label>Request numbers</span><input type=text name=requests placeholder=\"12 15 16\" required></label></div>\
<button type=submit class=\"btn btn-primary\">Mark delivered</button></form></section>"
    );
    page_with_bar("Admin · Settings", &admin_topbar(token, admin_name, NavTab::AdminSettings), &format!(
        "<div class=page-head><h1>Settings</h1><p class=meta><code>intake</code>: all or approved-only · <code>global-cap</code>: new requests an hour below band 2 · \
<code>work-bits</code>: registration proof-of-work floor (0 is off) · <code>poll-s</code>: device polling interval in seconds.</p></div>{out}"
    ))
}

fn admin_journal(s: &Shared, req: &Request, token: &[u8; 32], admin_name: &str) -> Result<Response, Refusal> {
    let from = util::fields(&req.query).and_then(|f| field(&f, "from").and_then(number)).unwrap_or_else(|| s.hub.events.saturating_sub(199).max(1));
    let lines = s.journal.lines(from, 200).map_err(|e| refuse(500, "journal", format!("the journal cannot be read: {e}")))?;
    let rows: String = lines.iter().map(|(n, l)| format!("<tr><td class=meta>{n}</td><td><code>{}</code></td></tr>", html(l))).collect();
    let earlier = from.saturating_sub(200).max(1);
    Ok(page_with_bar("Admin · Journal", &admin_topbar(token, admin_name, NavTab::AdminJournal), &format!(
        "<div class=page-head><h1>The journal</h1>\
<p class=meta>Every state-changing event in order, from line {from} · <a href=\"/hub/admin/journal?from={earlier}\">Earlier entries</a></p></div>\
<div class=scroll><table><thead><tr><th>Line</th><th>Event (JSONL)</th></tr></thead><tbody>{rows}</tbody></table></div>"
    )))
}
