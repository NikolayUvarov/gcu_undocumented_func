# `mast` — Mastodon and Fediverse Text Client

`mast` (`mast/`, protocol module `libmind::mastodon`, tasks `254-COM-0012` and `254-COM-0013` under main task `issues/254-mastodon-text-client.md`) is MIND Core's console and full-screen `mind::tui` client for Mastodon and Mastodon-API-compatible Fediverse instances (Mastodon, GoToSocial, Akkoma, Pleroma) over HTTPS / TLS 1.3.

## Transport Security and Privacy Notice (`MC-12.3`)

- **No end-to-end encryption:** Mastodon and ActivityPub encrypt connections in transit with TLS 1.3, **not** end-to-end. Both your instance operator and every recipient's instance operator can read posts — including posts published with `direct` ("mentioned people only") visibility. `mast --help`, `mast login`, and the TUI header state this plainly.
- **Zero automatic subresource fetches (`MC-11.5`):** Post HTML is untrusted input reduced to plain text by `libmind::html`. `<script>`, `<style>`, and hidden blocks are discarded; Unicode bidi overrides and C0/C1/CSI terminal escapes are scrubbed; deceptive links expose their real `https://` target beside the label; custom `:shortcode:` emoji and media attachments render as safe text placeholders (`:shortcode:`, `[image WxH: alt]`, `[video]`, `[audio]`); remote images, avatars, and link-preview cards are **never** fetched automatically.
- **Least authority (`MC-3.1`, `MC-10.3`, `MC-11.6`, `MC-11.9`, `MC-11.11`):**
  - Network connections are restricted to `mast`'s flow grant in `netpolicy.txt` (or explicit `socket::ask` user consent when downloading user-requested media from a separate CDN host, `MC-11.6`).
  - Plain `http://` instances and media URLs are refused; TLS 1.3 server certificates are verified via `BADGE_TLS_NO_DEVICE` against `tlsroots.pem` (or an optional `--pin <spki-sha256-hex>`).
  - OAuth 2.0 bearer tokens, client secrets, and PKCE verifiers live strictly in `keystore` (`SLOT_SECRETS`, `000-NET-0045`), never in `SLOT_OWN` config files, never on the command line (`--token` on argv is refused), and never in `?access_token=` query parameters (`Authorization: Bearer` headers only, scrubbed by `mastodon::redact_token`).
  - Untrusted HTTP response heads and JSON bodies are parsed inside an isolated `mind::parse::Session` helper process (`SLOT_PARSE`, `MC-11.11`).

## Network Grant (`netpolicy.txt`)

Add a flow grant for your Mastodon instance before logging in:

```text
mast mastodon.example tcp 443 600 10485760
```

## Console / Script Commands

`mast` drops `SLOT_WINDOW` immediately on all CLI subcommands and exits with `0` (success), `1` (refused by network policy `MC-11.6`, TLS certificate/pin, OAuth/API error, or post character limit), or `2` (usage error, missing setup, or timeout / no answer):

```text
# Interactive OAuth 2.0 + RFC 7636 PKCE (S256) login (reads pasted OOB code via no-echo secret line):
mast login https://mastodon.example

# Two-step scripted OAuth 2.0 + PKCE login:
mast login https://mastodon.example --prepare-pkce
mast login https://mastodon.example --code-file ram:oauth.code

# Or import a pre-issued OAuth token from a file into keystore:
mast login https://mastodon.example --token-file ram:mast.tok

# Verify account and instance character limit:
mast me

# Timelines and HTTP Link pagination (never guesses IDs):
mast timeline home --limit 20
mast timeline home --next
mast timeline local
mast timeline federated
mast timeline tag:mindcore

# Conversation thread (ancestors, focal post, replies):
mast thread <status_id>

# Publish with Content Warning, visibility, media + alt text, and Idempotency-Key (MC-6.6):
mast post "Hello Fediverse" --cw "release notes" --visibility unlisted --media ram:plot.png --alt "Latency plot"
mast edit <status_id> "Updated post text" --cw "release notes"
mast delete <status_id>

# Interactions, relationships, notifications, search, media download, and live SSE stream:
mast boost <status_id>
mast fav <status_id>
mast bookmark <status_id>
mast follow @bob@remote.example
mast notifications --since <id>
mast search "capabilities"
mast media-get <status_id> ram:image.png
mast stream user --max-events 5 --timeout 30
mast logout
```

## Full-Screen `mind::tui` Interface (`wm`)

Run `mast` with no subcommand inside `wm`'s shell window (`Ctrl+Alt+F5`):

- `1`..`6` or `Tab` + `Up`/`Down`: switch between `Home`, `Local`, `Federated`, `Notifications`, `Bookmarks`, and `Favourites`.
- `Up`/`Down`, `PageUp`/`PageDown`, `Home`/`End`: move through posts.
- **Content Warnings (`spoiler_text`) start folded:** press `Enter` once to unfold a CW post in place (`w` folds/unfolds again); press `Enter` on an unfolded post (or `t` at any time) to open the full **Thread Context** view (`Esc` returns to the feed).
- `c` / `r`: open **Compose** or **Reply**, featuring a live character counter against the instance's `max_characters`, `Visibility` selector (`Space`), `CW` spoiler line, optional media file + alt text, and `Ctrl+S` / `F2` single-submit `Idempotency-Key` lock (`MC-6.6`).
- `b` boost, `f` favourite, `k` bookmark, `d` save media attachment into `ram:` or `data/`, `n` load next page from the server's HTTP `Link` cursor, `/` `/api/v2/search`, `u` refresh, `q` quit.
- While open, `mast` polls `/api/v1/streaming` over TLS 1.3 SSE so live posts, edits, deletions, and notification badges arrive automatically.
