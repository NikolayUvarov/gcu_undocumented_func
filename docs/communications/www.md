# `www` — Lynx-Manner Text Web Browser (`255-COM-0008`)

`www` is MIND Core's text web browser (`issues-done/255-text-web-browser.done`): it fetches documents over HTTPS (TLS 1.3) or from granted local `file:` paths, lays out HTML as wrapped plain text with numbered `[1]`..`[N]` links and interactive forms, and runs either as a console filter (`--dump`) or as a full-screen `mind::tui` window inside `wm`.

## Scope & Security Boundaries (`MC-12.3`)

- **Static HTML only (`MC-11.5`):** `www` never executes JavaScript (`<script>` blocks are stripped and `<noscript>` content is shown), and never fetches external CSS stylesheets, images, frames, fonts, or beacons. `<img>` renders as `[alt]` (or `[image]` when `alt` is omitted), while `<iframe src>` and `<meta http-equiv="refresh">` are disclosed as numbered links that are followed only when the user explicitly selects them. `mailto:` links are displayed in full and never followed automatically.
- **Isolated parser boundary (`MC-11.11`, `parse.wit` 5.2):** Every untrusted HTTP response head (status, framing, `Content-Type` charset, and `Set-Cookie` lines) **and** every untrusted HTML body (streaming zero-`alloc` WHATWG HTML5 tokenizer and tree builder) are parsed inside `www`'s isolated `parse --session` helper process (`SLOT_PARSE` / `Endpoint::LOADER`, holding only its session endpoint, `STAT CAPS=1`). The `www` process — which holds cookies, HTTP Basic credentials, and bookmarks — receives only the typed `ParsedDom` tree and lays it out locally (capped at 2 MiB decoded body and 256 KiB rendered text).
- **HTTPS by default:** Plain `http://` is refused (exit status `1` in `--dump` mode, or an explicit unencrypted confirmation prompt in interactive TUI mode) unless `--insecure-http` is passed, and is marked `[PLAIN HTTP - UNENCRYPTED]` on screen.
- **Cookies off by default (RFC 6265):** `Set-Cookie` headers (`Expires`, `Max-Age`, `Domain`, `Path`, `Secure`, `HttpOnly`, `SameSite`, `__Secure-`/`__Host-`) are ignored unless the user explicitly enables cookies for that host (`--allow-cookies` on the command line or `c` in the TUI). Third-party cookies are never stored or sent.
- **No WebAuthn or JavaScript SPAs:** Sites requiring client-side JavaScript rendering or WebAuthn cannot be used interactively in `www`.

## Authority (`MC-3.1`, `MC-11.6`, `MC-11.11`)

- **Network (`SLOT_NETWORK`):** Governed strictly by `netpolicy.txt` (`www dns` and `browse www public tcp 80,443 <seconds> <bytes>`, `000-NET-0049`). When an interactive session visits a host outside static grants, `www` requests one-shot runtime user consent through `socket::ask` (`--no-ask` disables prompting and exits with `4`).
- **TLS (`SLOT_TLS`):** Badged `BADGE_TLS_NO_DEVICE` and verified against Mozilla root certificates in `tlsroots.pem` (`000-NET-0046`). Pressing `=` (or passing `--info` with `--dump`) displays the negotiated TLS 1.3 cipher suite and ECDHE key-exchange group reported by `tls` (`idl/tls.wit` 2.0 verifies X.509 chain issuer and validity internally against `tlsroots.pem`).
- **Own directory (`SLOT_OWN`, `000-KRN-0170`, `data/apps/www/`):** Stores `bookmarks.html` and per-allowed-host `cookies` (`# mind-www-cookies v2`).
- **Files (`SLOT_FILE`):** Read for `file:` URLs (`ram:` and `data/` without `..`) and `<input type="file">` (`multipart/form-data`); written only on explicit `-o <path>` or TUI `d` save into `ram:` or `data/`.
- **Window (`SLOT_WINDOW`):** Kept only for interactive TUI runs; dropped immediately on `--dump`, `-o`, and `--help` invocations.

## Usage

### Console / Scripted Mode (`--dump`)

```text
www --dump [--links] [--info] [--width 78] https://example.org/
www --dump --source https://example.org/
www --dump --form 1 --field q=mind https://example.org/
www --dump file:data/notes.html
www -o ram:archive.bin https://example.org/archive.bin
```

### Interactive Full-Screen TUI Mode (in `wm`)

Start `wm`, open the shell window (`Ctrl+Alt+F5`), and run:

```text
www https://example.org/
```

| Key | Action |
|---|---|
| `Up` / `Down` or `Tab` | Move between numbered `[N]` links and form controls |
| `0`..`9` then `Enter` | Jump directly to item `[N]` and activate it |
| `Enter` | Follow link, edit/toggle form field, or submit form button |
| `Left` / `Right` | Back / Forward in session history |
| `PgUp` / `PgDn` | Scroll page |
| `g` | Open URL prompt |
| `/` (`n` / `N`) | Search text in page (next / previous match) |
| `=` or `u` | Toggle page, HTTP status, and TLS security info |
| `\` | Toggle raw HTML source view |
| `c` | Allow or clear/disallow cookies for the current host |
| `b` / `B` | Bookmark current page / open `bookmarks.html` |
| `d` | Save current page or selected link target into `ram:` or `data/` |
| `r` | Reload current page |
| `q` | Quit (with confirmation) |

## Exit Statuses

| Code | Meaning |
|---|---|
| `0` | Success |
| `1` | Plain `http://` refused without `--insecure-http` |
| `2` | Invalid command-line arguments or unsupported URL |
| `3` | Local file or own-directory error |
| `4` | Network destination denied by policy (`MC-11.6`) |
| `5` | TLS server certificate verification failed |
| `6` | DNS, TCP, TLS transport, or HTTP framing/compression error |
| `22` | HTTP status `>= 400` when `-f` / `--fail` is set |
| `47` | Redirect limit exceeded (`> 10` hops) or HTTPS-to-HTTP downgrade |
