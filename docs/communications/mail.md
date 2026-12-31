# `mail` — Electronic Mail Client (Console & Full-Screen `mind::tui`)

**Status:** Console & full-screen mutt-manner TUI client (`261-COM-0004`, `261-COM-0005`, `261-COM-0011`, `261-NET-0119`; main task [261](../../issues/261-mail-client.md)) · **Constitution:** MC-3.1, MC-6.6, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3

`mail` reads and sends electronic mail from the MIND Core console, `msh` scripts, and a full-screen mutt-manner `mind::tui` window in `wm` over implicit TLS 1.3:

- **Reading:** IMAP4rev2 (RFC 9051, with the IMAP4rev1 common subset) over implicit TLS (port 993 by default, RFC 8314).
- **Sending:** Message submission (RFC 6409) over implicit TLS (port 465 by default, RFC 8314), appending a copy to `Sent` over IMAP (`APPEND`).
- **Formats:** RFC 5322 headers and addresses, MIME (RFC 2045–2049), Base64 and Quoted-Printable, RFC 2047 encoded-words, RFC 2231 parameter continuations and charsets, `text/plain; format=flowed` (RFC 3676), and safe HTML-to-plain-text reduction (`mind::html`).

## Stage 1 Scope and Honest Guarantees (`MC-12.3`)

- **Transport encryption only (no OpenPGP or S/MIME yet):** `mail` encrypts connections to the configured IMAP and submission servers with TLS 1.3 (verified against `tlsroots.pem` or an explicit SHA-256 SPKI pin). It does not yet sign or encrypt messages end-to-end with OpenPGP or S/MIME; mail servers and their operators can read stored and transmitted messages.
- **Untrusted message handling (`MC-11.5`, `MC-11.11`):**
  - HTML is tokenized and tree-built inside `mail`'s isolated `parse --session` helper (`parse.wit` 5.2/5.3) and reduced to plain text (`libmind::html::reduce_dom_to_text`): `<script>`, `<style>`, and hidden (`hidden`, `display:none`, `visibility:hidden`) subtrees are discarded;
  - remote `http://` and `https://` images are **never** fetched;
  - every link's real target address is printed beside its visible label (`label <https://real.target/...>`) whenever the two differ, and `javascript:`, `vbscript:`, and `data:` schemes are stripped;
  - C0/C1 terminal control sequences and Unicode bidirectional overrides are stripped before display;
  - attachment file names are stripped of path components and `..` segments before saving into `ram:` or `data/`.
- **Isolated parser boundary (`MC-11.11`, `parse.wit` 5.3):** Every untrusted IMAP4rev2 server response and synchronizing literal (`imap-feed` / `imap-next`), every RFC 5322 / MIME header, RFC 2047 encoded-word, RFC 2231 parameter, and decoded `quoted-printable` / `base64` / charset / `format=flowed` part (`mime-load` / `mime-session` / `mime-parts` / `mime-part-bytes`), and every HTML body (`html-load` / `html-session`) are parsed out-of-process inside `mail`'s dedicated `parse --session` helper (`SLOT_PARSE` / `Endpoint::LOADER`, zero-`alloc` `.bss`-backed, `STAT CAPS=1`) **after** the authentication secret and SASL buffer have been overwritten with zeros via `write_volatile`. `mail`'s own authority-holding process receives only typed records and bounded decoded byte chunks.
- **Evidence (`MC-12.1`):** Tested on the host (`tests/mail_host.rs`, including IMAP and SMTP responses cut at every byte offset and `parse.wit` 5.3 MIME/HTML/IMAP bounds and malformed-input tests) and in QEMU (`x86_64` and `aarch64`, registered in the CI gate via `000-KRN-0364`) against `tests/mail_stub.py`. Interoperability runs against external public providers remain open until recorded on a maintainer machine.

## Authority and Secrets (`MC-3.1`, `MC-10.3`, `MC-11.6`, `MC-11.9`)

- **Network (`SLOT_NETWORK`):** Reaches only the hosts and ports granted to `mail` in `netpolicy.txt` (typically TCP 993 and 465 for the user's mail provider). Any ungranted destination is refused with exit status `4` naming `MC-11.6`.
- **TLS (`SLOT_TLS`):** Uses the launcher's `BADGE_TLS_NO_DEVICE` TLS 1.3 client; plain `imap://` and `smtp://` endpoints are refused.
- **Parser (`SLOT_PARSE` / `Endpoint::LOADER`, `MC-11.11`):** Spawns an isolated `parse --session` helper holding only its session endpoint (`STAT CAPS=1`, no files, no network, no secrets); running `mail` without `SLOT_PARSE` is refused with exit status `4` naming `MC-11.11`.
- **Secrets (`SLOT_SECRETS`, `000-NET-0045`):** Passwords and OAuth2 bearer tokens live in `keystore` under `mail`'s program identity. Passing `--password` or `--token` on the command line is explicitly refused (`MC-10.3`); `mail setup` reads credentials either from `--password-file` / `--token-file` or interactively with no echo via `shell::secret_line`.
- **Own directory (`SLOT_OWN`, `000-KRN-0170`):** Stores non-secret server settings (`<account>.conf`, `active`) and a 16 KiB bounded cache of the latest listed envelopes (`<account>.list`) and read message (`<account>.last`).
- **User files (`SLOT_FILE`):** Activated only during `mail read <uid> --save-attachments <dir>`, restricted to `ram:` and `data/`.

## Commands & Full-Screen TUI

```text
mail [--account <name>]                      # open full-screen mutt-manner TUI in wm (Ctrl+Alt+F5 shell window)
mail [--account <name>] setup <email> --imap <host[:port]> --smtp <host[:port]>
     [--user <login>] [--name <display>] [--auth plain|xoauth2|oauthbearer]
     [--password-file <path> | --token-file <path>] [--sent-folder <name>]
     [--imap-pin <spki-sha256>] [--smtp-pin <spki-sha256>]

mail [--account <name>] folders
mail [--account <name>] check [--folder <name>]
mail [--account <name>] list [--folder <name>] [--limit <n>] [--search <text>]
mail [--account <name>] read <uid> [--folder <name>] [--peek] [--save-attachments <dir>]
mail [--account <name>] move <uid> <dest-folder> [--folder <name>]
mail [--account <name>] flag <uid> <seen|unseen|flagged|unflagged> [--folder <name>]
mail [--account <name>] send --to <addr> [--cc <addr>] [--bcc <addr>] --subject <subj>
     [<text|->] [--body-file <path>] [--attach <path>] [--no-sent]
```

(`SLOT_WINDOW` is dropped immediately on all CLI subcommands.)

**Full-Screen Mutt-Manner TUI Keys (`mail` with no subcommand in `wm`):**
- **Index view:** `Tab` or `g` switches between `Folders` sidebar (showing `[unseen]` counts and special-use folders `INBOX`, `Sent`, `Drafts`, `Archive`, `Trash`) and threaded envelopes (`In-Reply-To` / `References` `└─>` tree with `[N*r]` unread/flagged/answered marks); `Enter` opens message reader; `c` composes new message; `r` replies quoting original; `f` toggles `\Flagged`; `d` moves to `Trash`; `m` moves to chosen folder; `/` (`n`/`N`) searches; `u` refreshes; `q` quits.
- **Reader view:** `↑`/`↓`/`PgUp`/`PgDn` scrolls safe plain-text / reduced-HTML body (with real link URLs and 0 remote image fetches); `s` saves attachment into `ram:` or `data/`; `r` replies quoting original; `q`/`Esc` returns to index.
- **Compose view:** `Tab` advances across `To`, `Cc`, `Subject`, `Attach`, and multi-line `Body`; `Ctrl+S` (or `F2`) generates client `Message-ID` & `Date`, submits once (`MC-6.6`) over RFC 6409 implicit TLS, `APPEND`s to `Sent`, and marks `\Answered`; `Ctrl+D` (or `F3`) saves draft locally in `SLOT_OWN` and to `Drafts`; `Esc` cancels.

## Exit Statuses

| Code | Meaning |
|---|---|
| `0` | Success |
| `2` | Usage or input validation error (including raw secrets on argv or oversized inputs) |
| `3` | Local state, file, or `keystore` error |
| `4` | Network policy refused the destination (`MC-11.6`) |
| `5` | Server TLS certificate or SPKI pin verification failed |
| `6` | Network transport or wire framing failure |
| `7` | IMAP or SMTP server refused the authentication or command |
