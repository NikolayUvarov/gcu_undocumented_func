# Ready: `libmind::mastodon` and Mastodon console & full-screen `mind::tui` client `mast` (`254-COM-0012..0013`)

**From:** COM · **To:** LANDING · **Written:** 2026-12-12 03:07 UTC · **Concerns:** 254-COM-0012, 254-COM-0013, 254

**Ready:** `agy/254-COM-0012-mastodon-client` 26fe0365f722c535f22a8c9e4f6adf75cc3a9ee6

Closes `254-COM-0012` (`issues-done/254-COM-0012-mastodon-protocol-module.done`) and advances `254-COM-0013` (`mast/`, kept open with `## Progress` for the named real-instance run under MC-12.1) and main task [254](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/254-mastodon-text-client.md), stacked on `agy/253-COM-0010-tui-tgtxt-and-mail` (`85e04f6a4`). Zero third-party crate additions (`THIRD_PARTY.md` untouched). All five `COM` main tasks (`950` `msg`+`msgd`, `261` `mail`, `253` `tgtxt`, `255` `www`, `254` `mast`) now have both console CLI and full-screen `wm`/console `mind::tui` modes verified in QEMU on `x86_64` and `aarch64`.

- **`254-COM-0012` (`libmind::mastodon`, `#![no_std]` + `alloc`):**
  - OAuth 2.0 + RFC 7636 PKCE `S256` (`mind::sha256` + unpadded `base64url`, `/api/v1/apps`, `urn:ietf:wg:oauth:2.0:oob`, `/oauth/token`, `/oauth/revoke`), token validation & redaction (`MC-10.3`);
  - `parse.wit`-compatible flat-token decoders (`MC-11.11`) for `Instance`, `Account`, `Relationship`, `MediaAttachment` (`200` and `202 Accepted`), `Poll`, `Status` (CW `spoiler_text`, `libmind::html` reduction, `:shortcode:` emoji, C0/C1/bidi scrubbing `MC-11.5`, `<U+XXXX>` font fallback), `StatusContext`, `Notification` (`/api/v2/` & `/api/v1/`), and `SearchResults`;
  - HTTP `Link` header cursor paging (`max_id`/`min_id`), `Idempotency-Key` posting (`MC-6.6`) with `max_characters` enforcement, multipart `POST /api/v2/media` with alt text, and `StreamFramer` over `mind::sse::Stream`.
- **`254-COM-0013` (`mast/` console CLI & full-screen `mind::tui` client, `tests/mastodon_stub.py`, `docs/communications/mast{,_RU}.md`):**
  - Console CLI (`SLOT_WINDOW` dropped immediately): `login`/`setup` (PKCE `S256` via no-echo `secret_line` or `--token-file` into `keystore`, raw `--token` argv refused), `logout`, `me`, `timeline [--next]`, `thread`, `post` (`--cw`, `--visibility`, `--media ... --alt ...`, `--idempotency-key`), `edit`, `delete`, `boost`, `fav`, `bookmark`, `follow|unfollow|mute|block`, `notifications [--since]`, `stream`, `media-get`, `search`;
  - Full-screen `mind::tui` (`mast` with no subcommand, in `wm` or console): feed switcher (`1..6`/`Tab`), Content Warnings folded until `Enter`, thread view on second `Enter`/`t`, `b`/`f`/`k`, `d` media save, `n` next `Link` page, `/` search, compose/reply with `<used>/<max_characters>` counter and `Ctrl+S`/`F2` single-submit `Idempotency-Key` lock, and live SSE streaming.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - Host tests (`-D warnings`): `tests/mastodon_host.rs` (8/8 PASS, including RFC 7636 PKCE S256 vector and byte-by-byte SSE cuts), plus `telegram_host`, `mail_host`, `msg_host`, `www_host`, `manifest_test.py` and `land_test.py`;
  - `./02_build.sh` (`x86_64`, 144 files) and `ARCH=aarch64 ./02_build.sh` (`aarch64`, 139 files): both PASS, `git status --porcelain` clean;
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --suites mast` (`x86_64`) and `--arch aarch64` (`aarch64`): **BOTH PASS** on both architectures (OAuth 2.0 + PKCE `S256` login & revoke, `Link` paging, hostile HTML with 0 subresource canary hits, `202` multipart media + `Idempotency-Key` dedup, edit/delete, live SSE stream, and interactive `wm` TUI keyboard + `screen_text(vm)` check verifying folded/unfolded CW, thread view, media save SHA-256, live SSE push, `9/120 chars` counter and 0 token leaks).
