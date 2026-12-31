# `improve`: on any computer, and on MIND Core

**Version:** 8 (2026-12-30): `--ca BUNDLE.pem` and `--proxy URL|none` in host `improve`, and 30-minute pairing codes (100003-APP-0400); 7 (2026-12-23): `improve window` by touch (100003-APP-0202, item 3); 6 (2026-12-16): a new request from `improve window`, and its draft (100003-APP-0202); 5 (2026-11-21): `hub-api 3`, a proposal answered with `--accept`, `--correct` or `--decline` (100003-APP-0155); 4 (2026-11-21): the shell's notice and `wm`'s mark (100003-APP-0153); 3 (2026-11-21): the user's check of the result on MIND Core; 2 (2026-11-21): MIND Core's `improve` (section 5, 100003-APP-0151); 1 (2026-11-21) · **Tasks:** [100003-APP-0150](../../issues-done/100003-APP-0150-improve-on-a-host.done), [100003-APP-0151](../../issues-done/100003-APP-0151-improve-on-mind-core.done) · **Design:** [README.md](README.md), sections 2, 4 and 10 · **Owner:** tools track (`APP`)

`improve` is MIND Hub's client for a computer that is not a MIND machine: Linux, macOS, any Unix. Through it a person files a request, answers the agents' questions and gives the verdict on the result. It also lists, pairs and revokes the person's devices. It speaks `hub-api 3` to a hub of `tools/mindhub`, signing each call with a key of its own. A browser does the same through the hub's pages; a MIND machine will do it with its own `improve` (stage 4), with the same commands.

This page says what is built and tested on the host. It is not a guarantee about any other configuration (MC-12.1, 12.3).

## 1. Setting it up

```sh
cargo build --release --manifest-path improve/host/Cargo.toml
improve setup --hub https://hub.example.org:8443 --pin <the hub key's SPKI SHA-256>
# or, behind a TLS-terminating frontend with a public/custom CA chain (e.g. RSA or ECDSA):
improve setup --hub https://hub.example.org --ca /etc/ssl/certs/ca-certificates.crt [--proxy http://HOST:PORT|none]
improve register --display-name "Your name" [--contact you@example.org] [--name laptop]
improve status
```

- **Its directory:** `$XDG_CONFIG_HOME/mind-improve`, or `~/.config/mind-improve`; `--dir DIR` first names another.
  - `hub.conf` holds the hub's address, either its `pin` lines or `ca <path>`, and an optional `proxy <host:port|none>`.
  - `device.key` holds this device's Ed25519 key, made at `setup` and readable by its owner alone. The key never leaves the computer; the hub knows the device by its public half.
  - `seen` holds the time of the last news `watch` showed.
- **Only TLS off this machine:**
  - A hub off this machine is reached by `https://` alone, known either by its key's SPKI SHA-256 (`--pin`, as the hub prints it at its start) or by a chain to a CA PEM bundle (`--ca BUNDLE.pem`, for hubs behind TLS-terminating RSA or ECDSA frontends or proxies, 100003-APP-0400). `--pin` and `--ca` are mutually exclusive. Either way every call is signed over the hub's challenge.
  - By default an `https://` hub uses `HTTPS_PROXY` (`CONNECT`) unless `NO_PROXY` names the host or it is loopback; `--proxy http://HOST:PORT` persists an explicit proxy, and `--proxy none` disables `HTTPS_PROXY`.
  - `http://` is taken for a hub on this machine's loopback.
- **Registration:**
  - A new user gives a display name. The device waits until the admin approves it; `improve status` shows the admin's words, and `improve answer TEXT` answers a question.
  - Another device of the same user registers with `--pair CODE`, a code from `improve pair` on an approved device. It is approved by the code.
  - A proof of work, when the hub asks one, is solved before the registration is sent.

## 2. The commands

| Command | What it does |
|---|---|
| `new --title T --text T` (or `--text-file F`) | A request: `--kind fault` (the default), `improvement` or `capability`; `--private`; `--security`, private always; `--named`, the user's name on the board once it is a task; `--attach log:PATH` (or `hardware:`, `screenshot:`, `text:`) |
| `list`, `show N` | The user's requests, with a question that waits; one request's text, attachments and thread |
| `reply N TEXT` | A comment; with `--answer #Q` the answer to question Q, which may carry attachments |
| `reply N [TEXT] --answer P --accept`, `reply N TEXT --answer P --correct\|--decline` | The answer to the agents' proposal P: accepted, with or without words; corrected or declined, with them. `list` marks a proposal that waits, and `show` names the command |
| `check N works\|partly\|does-not-work --release R TEXT` | The verdict, once the device runs the release that carries the request |
| `watch` | News at the hub's interval: a request that changed, a question that waits. `--once` looks once. A hub out of reach is asked again later and later, up to 15 minutes |
| `devices`, `pair`, `revoke DEVICE` | The user's devices; a pairing code for 30 minutes; a device revoked, named by the start of its ID |
| `export [FILE]` | All the hub keeps of the user, as JSON |
| `delete N`, `delete-account --yes` | A request no track took, deleted; the account deleted (its requests no track took, its devices, its name) |

- **What leaves the computer is shown first.** `new` shows the request and each attachment: its kind, name, size and SHA-256, and the file it is read from. A reply with attachments is shown the same way. Then it asks `send it? [y/N]`, and anything but yes sends nothing. `--yes` answers for a script.
- **A refusal says why.** It names the hub's limit and its words, and, for a limit of time, when it ends: `refused (429 requests): 1 requests a day, a burst of 1, at this trust; again in 23 h 59 min`.

## 3. Its tests

`scripts/host_tests.sh` runs them: `cargo test --manifest-path improve/host/Cargo.toml`, against a hub of `tools/mindhub` on loopback in the same process.

- **Every command:**
  - the setup and the key's mode;
  - the registration with the admin's question and the answer;
  - a request with an attachment, refused by a no and sent by a yes;
  - band 0's limit, with when it ends;
  - a question and its answer with an attachment;
  - a verdict refused before the device runs the release;
  - `watch`;
  - a phone paired, listed and revoked;
  - the export;
  - a request and the account deleted, and their words gone from the hub's journal.
- **A proposal** (100003-APP-0155): marked in `list`, named in `watch`, its command in `show`; refused without `--answer`, with two consents, a correction with no words, and an answer with no consent; accepted with no words, a second one corrected, and the track reads both.
- **A flagged request:** it says it waits for the admin.
- **Usage:** an unknown command or flag is named.
- **TLS, `--ca` and `--proxy`** (100003-APP-0400): `setup --ca BUNDLE.pem` and `--proxy http://HOST:PORT` / `--proxy none` tested in `improve/host/tests/improve.rs` against TLS 1.3 hubs with both RSA and P-256 certificates, directly and through an HTTP `CONNECT` proxy, including wrong-CA, empty-bundle, `--pin`+`--ca`, and invalid-proxy refusals. Pin-based TLS is also covered by `tools/mindhub`'s conformance suite with Ed25519 and P-256 keys.

## 4. Not done yet

- **Windows:** the key file's mode is a Unix one, and its build there has not run.
- **Attachments' kinds:** a file's kind is the one the person names. Nothing reads a file to see what it is, and nothing filters a log by its lines (design 9: the kinds of lines the user picks).

## 5. On MIND Core

`improve` is a console program of MIND Core with the same commands (100003-APP-0151). Their words are given on its command line, and a quoted word, `"…"` or `'…'`, stays whole.

```text
improve setup mind.example.org 203.0.113.5 8443 <the hub key's SPKI SHA-256>
improve register "Your name" --name laptop
improve new fault 'The fan is loud' 'At idle, since the last update'
improve list
improve show 1
improve reply 1 'Two fans, one stopped' --answer 2
improve reply 1 --answer 4 --accept
```

- **Its authority** is the design's (section 9 of [README.md](README.md)):
  - **The network:** a flow grant to the hub's host on its port alone. A host its grant does not name is asked of the user (socket.wit 2.8), and a line of the network policy names it for good: `improve 203.0.113.5 tcp 8443 …`.
  - **TLS:** to the hub's pinned key alone (`connect-pins`, the SPKI SHA-256 the hub printed at its start), with no device certificate. Another key is refused, whoever signed it.
  - **Its key:** its own Ed25519 key, made at `setup`, kept as its own secret in `keystore` (`hub-key`). No other program reads it.
  - **Its files:** its own directory, `system/own/improve/`, for `hub.conf`. `setup NAME ADDRESS|dns PORT PIN [PIN]` writes it; `dns` resolves the name.
- **What it reads:** it holds a long-term key and the network, so it parses nothing of the hub's itself (MC-11.11).
  - The `parse` service reads each answer, and `improve/proto` builds its tree and checks it against the API's forms.
  - Each call is signed over a fresh challenge, read from the body of `GET /hub/v1/challenge`, as `mind::http` hands a program no header of the hub's own.
- **What leaves the machine is shown first:** `new` prints the request and asks `send it? [y/N]`, and `--yes` answers for a script.
- **Attachments:** `--attach log|hardware|screenshot|text:FILE` on `new`, on an answer and on a verdict.
  - The file comes from the user's files the shell lends (`REQUEST_FILES`, `ram:` and `data/` among them).
  - Each one is shown before it is sent, with its kind, name, size and SHA-256, and its bytes go after its request or message.
- **`watch [--once]`:** the news since the last look (kept as `seen` in its own directory), at the hub's interval, until Esc.
- **`export FILE`:** all the hub keeps of the user, written as the hub sent it into a user's file such as `ram:hub.json`. Nothing of it is parsed on the machine, so its length is the answer's bound, 64 KiB.
- **A proposal's answer:** `reply N --answer P --accept`, or with a text `--correct` and `--decline`, as on a host.
- **What waits for the user** (100003-APP-0153): a request with an open question or proposal of the agents, or whose check waits.
  - `list`, `watch` and each change of the user's (`reply`, `check`, `version`, `delete`) keep their numbers in the user's files, `data/improve/waiting`, when they changed: a comment line, `change N` (the count of its writes), then the numbers.
  - The shell says them above its first prompt, as `improve` last saw them: `IMPROVE: 2 REQUESTS WAIT FOR YOU: #1 #4 (improve list)`. It reads the file every 5 s, a program running or not, and says a change above its prompt on the console shown once no program is in front there. `change` tells it of a write it missed: the same requests gone and back between two looks.
  - `wm` marks them at its top bar's right end, ` HUB 2 `, and a click names them.
  - The file is as fresh as `improve`'s last look: `improve watch &` keeps it so while it runs.
- **Its window** (100003-APP-0163): `improve window` opens a text window of its own in `wm`, with what the shell lends `improve`. A click on `wm`'s mark starts it: `wm` asks the shell (`shell.wit` 1.13 `hub-window`), which opens its window and runs it there as typed, since a program `wm` starts gets no network of `wm`'s. Typed in the shell's window, or a console while `wm` runs, it opens the same. With no window manager running it ends and says so: the window broker marks a window no manager shows (`STATE_HIDDEN`), and `improve` leaves no window of its last lines waiting for a key there. Its other commands give the broker's client back at the start, so an error of theirs opens no such window either.
  - **The list:** each request's number, state and title, and what waits on it (`a question for you`, `a proposal for you`, `your check`, `the admin`). ↑↓ PgUp PgDn Home End choose, Enter opens, `n` a new request, `g` or F5 reads it again, Esc ends.
  - **A request:** its kind, state and task, its text, the note on its release, then its thread, wrapped and scrolled with ↑↓ PgUp PgDn. The bottom row names the keys for what waits:
    - `r` a comment; `a` the answer to the agents' open question;
    - an open proposal: `y` accepts it at once, `c` corrects it and `d` declines it, with a line;
    - a check that waits: `1` works, `2` partly, `3` does not work, with what the user saw, on the release this machine runs.
  - **A line** is typed on the bottom row: Enter sends it, Esc drops it. After a send the request and the list are read again, and `data/improve/waiting` kept. A refusal is said on the status line; the window stays.
  - **A new request** (100003-APP-0202, item 5): `n` opens a form of its kind, title, text and visibility. Tab, Shift+Tab and ↑↓ go through the fields, ←→ or Space change the kind and the visibility, Enter goes on from the title and ends a line in the text; typing stops at the title's 120 characters and the text's 8 KiB.
    - It is sent only by Enter on `[ Submit ]`, after the checks `improve new`'s form takes (improve/proto's `form::Request::check`, within the bounds every band shares: a refusal names the field and chooses it). A band's own bound, as its links or its requests a day, the hub checks and the status line says. It is never about security and never named on the board: those stay `improve new`'s flags.
    - Filed: `Filed as request #N: new`, and the request opened. Refused by the hub: `Not sent:` and why, the form kept.
    - The hub not reached, or its answer not read: `Not sent, kept as a draft on this device`, in `improve`'s own directory as `draft`, with its client's ID, so that a send again files it once. Esc leaves the form the same way, kept as a draft; `[ Drop ]` drops it and its draft. Where the directory cannot be written (a live boot's read-only `data/`), the form is kept in the window only, and the status line says so.
    - The window opened again with a draft says `A new request waits as a draft, not sent: n opens it`. A draft of another version than `improve draft 1` is not read, and is said.
  - **By touch, or a mouse** (100003-APP-0202, item 3): every action has a tap as well as a key.
    - A tap is a press let go on the cell where it went down. A tap on a request in the list opens it.
    - The keys the bottom rows name are pressed by a tap on them, the name or its words: `n new`, `Esc back`, `a answer #2`, `Enter send`, `Tab next`. ↑ and ↓, ← and → are a key each. The keys take as many rows as they need, so none is cut at a narrow window's edge (a phone upright).
    - In the form, a tap on a field's label or value chooses it. On a choice, `<` turns it back and the rest of it on. `[ Submit ]` and `[ Drop ]` act as Enter on them.
    - A drag with the button down, as `wm` gives a finger's swipe on a window in its touch mode, scrolls the list or the request by the rows moved, and is no tap. The wheel scrolls three rows a step. In the list the choice stays on the rows shown.
    - The text is typed on a keyboard or `wm`'s on-screen one (100005-APP-0197).
  - It logs each step: `[IMPROVE] WINDOW: 2 REQUESTS`, `… REQUEST #4`, `… SENT ON #4: Message #6 sent; the request is in-progress`, `… FILED AS #5: new`, `… NOT FILED: …`, `… NOT SENT (…); KEPT AS A DRAFT`, `… DONE`.
- **The version:** `improve` tells the hub the release this machine runs, so that a request a release carries awaits the user's check.
  - It reads it from the updater's reading client (`REQUEST_UPDATE_READ`, update.wit 2.1's badge 2), which answers `status`, `metadata` and `kept` and refuses all else. The shell lends it with nothing asked, as it changes nothing; a script names it `update-read`.
  - `check` and `show N` tell the hub when the updater's release differs from what the hub knows. `improve version` tells it by itself, `improve version RELEASE` a release named.
  - With no release from the updater, it says why: the client not lent, the updater not answering, or a boot from the volume's root, which runs no release (`… : improve version RELEASE`).
- **The check of the result** (design 6.3):
  - `show N` of a delivered request says whether the release that carries it is on this machine. If it is not: `your machine does not have release 202611211200 yet (it runs 202611201200): update apply, or wait for the update`. If the hub does not know what the machine runs, it says to tell it with `improve version`.
  - Once the machine runs it, the request waits for the check. `list` marks it, `watch` names it, and `show N` names the command.
  - `improve check N works|partly|does-not-work "WHAT YOU SAW"` gives the verdict on the release this machine runs, as the hub knows it; `--release R` names another.
- **Its check:** the QEMU suite `hub` (in the x86 network group) runs it against `tools/mindhub` on the host, over TLS by the hub's pin.
  - It goes from setup and registration through the admin's approval to a request with a log attached, the agents' question and its answer with a file, `watch`, the export, and a wrong pin.
  - The track's proposal waits, an answer with no consent is refused, and its correction from the machine reaches the track.
  - What waits: an earlier boot's file said above the first prompt; the agents' question said above a later prompt once `list` saw it, and again when the check waited; `wm`'s mark read off its screen.
  - Then the agents accept, work and land the request, and the admin delivers it in a release. `improve` says the machine does not run it, at an unknown version and at an older one. At that release the check waits, and the user's `works` verifies the request, with that release in the verdict.
  - The admin and intake read the attached bytes back. `tests/improve_host.rs` tests its words.
- **Not yet:**
  - **Answers past 16 KiB** are named as unread: `parse.json` reads no longer document. A text past 512 bytes within one is read whole, piece by piece (`parse.json-text`, parse.wit 5.1).
  - **Notices as they come:** the shell and `wm` say what `improve` saw at its last look. Nothing looks by itself unless `improve watch` runs.

