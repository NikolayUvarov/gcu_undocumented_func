# effector485: a small Effector over MIND Link

Russian: [effector485_RU.md](effector485_RU.md).

`effector485` lets an agent hand a machine on the link's cable a batch of work and come back to it, as it does with the maintainer's Effector machines ([docs/effector.md](../effector.md), section 3). Task: [800-LNK-0011](../../issues-done/800-LNK-0011-effector485.done).

- **The daemon** holds the cable as its one master ([protocol](protocol.md)) and keeps a queue of operations.
- **The command line** submits operations and reads them.
- **The other end** is MIND Core's `link` or [`mindlink serve`](mindlink.md).

It is built with `mindlink` (`tools/mindlink/build.sh`): `effector485` for Linux and WSL, `effector485.exe` for Windows.

## Starting the daemon

```bash
effector485 daemon COM22 --baud 460800                    # Windows, the RS-485 converter
effector485 daemon /dev/ttyUSB0 --baud 460800             # Linux
```

| Option | Default |
|---|---|
| `--baud`, `--payload`, `--timeout`, `--tries` | as for `mindlink` |
| `--listen <host:port>` | `127.0.0.1:8485` |
| `--state <dir>` | `.effector485` in the home directory: the queue and the results, kept across restarts |
| `--key-file <file>` | none. With it, every call must carry the file's text in the `X-API-Key` header. An address other machines reach is refused without it |
| `--addresses <n>[,<n>...]` | `0`: one machine, without an address. Several machines on one cable (below) |
| `--supervised` | off. Started by another program, the Effector agent's link mode ([remote-serial.md](../remote-serial.md), section 4.4): only on a loopback address and with `--key-file`, no page (`GET /` answers 404), and it ends when its standard input closes, as it does when that program ends, on Linux and Windows alike |

**Its first line** says where it listens. It then names each operation it starts, with its whole command (only the secret a shell line's `tpm seal` takes is left out), and says when the cable's other end comes or goes. While more than 512 bytes move in 5 s, it says every 5 s what the cable carried since it started, the speed each way, and how busy the line was: `the cable: sent 2.9 MiB (41.2 KiB/s), received 40.5 KiB (1.1 KiB/s); the line 92% busy` (800-LNK-0018). The line's share is reckoned at ten bits a byte at `--baud`.

**A restarted daemon:**
- finds its queue and its results, and keeps the idempotency keys;
- follows again the programs it had started;
- marks `lost` any other operation that was running when it stopped.

**Local, by design** (the maintainer, 2026-10-30):
- **What it is:** the daemon is the local way into the machine on the cable, with raised rights. With what `init` grants the machine's `link` it does what the machine's Effector agent may not do through the server: it writes `data/link/`, starts programs, puts a release for the updater, and restarts the machine. On MIND Core no word in `link.conf` narrows it (801-LNK-0044): the cable is physical access.
- **It is not opened** to sessions on other machines, through the Effector server or otherwise.
- **A session elsewhere** that needs a run on the cable asks the `LNK` track on `internal-dev-messages`. LNK runs it and posts the output.
- **`--key-file`** is for the maintainer's own other machines.
- **The maintainer's addition** (2026-11-08): local, and also reached through Effector's host agent under that host owner's policy, the agent running the daemon `--supervised` on its own loopback. Sessions still never reach the daemon's port directly.

## Several machines on one cable

One RS-485 pair can carry several machines, each at its own address (800-LNK-0026, the [protocol's version 2](protocol.md)). The wiring and the addresses are in [mindlink.md](mindlink.md), "Several machines on one line".

```bash
effector485 daemon COM22 --baud 460800 --addresses 1,2,3
effector485 --agent link-2 submit log --key LNK-log-2 --reason "LNK: the second machine's log" --wait
```

- **Each address is a machine** of the API's: `agent_id` `link-<n>`, and `link` for 0, the one machine without an address a cable may also carry. Without `--addresses`, the daemon serves `link` alone, as before.
- **Each machine has its own:**
  - queue: its operations run one at a time, in order;
  - lease: a lease on `link-1` holds back `link-1`'s changes alone;
  - state: `online`, its name, when it last answered.
- **The line is shared, exchange by exchange.** Each machine has a worker of its own, and the workers take the line in turn for one request and its answer. A long `put` to one machine therefore slows the others but does not stop them. A machine that does not answer is asked with one `hello` every 3 s, so it costs the others little. On a cable of one this holds too (800-LNK-0043), so that the line is free for its console in between.
- **Naming the machine.** With several, a submission and a lease name theirs, or are refused (400):
  - in the API, `agent_id` in the body;
  - on the command line, `--agent <machine>` or `EFFECTOR485_AGENT`.

  A lease's session and PIN hold only its own machine: an operation for another one with them is refused (409, `reservation_not_held`).
- **The state file** keeps each operation's `agent_id`. A restarted daemon that no longer serves a machine marks that machine's unfinished operations `lost`. A lease is kept in `reservation.json` for `link` and in `reservation-link-<n>.json` for the others.

## Operations

Each operation has:
- an `id`, which the daemon gives;
- an `idempotency_key` and a `reason`, both required.
  - **The key.** A second submission with a key already used answers the first operation and does nothing again. The same key for another kind is refused.
  - **The reason** names the track, the task and what runs, as on Effector.

**Statuses:**
- `queued`, then `running`;
- then one of `completed`, `failed`, `cancelled`, `timeout` or `lost`.

**The operations run one at a time,** in the order submitted: the cable has one master. A program started by `run` is followed between the other operations, so more work can be queued while it runs. A lease changes the order (below).

**Between operations,** after 2 s of quiet, the daemon sends the other end a POLL, which keeps the link's mark on its screen lit (800-LNK-0020) and finds a lost line before the next request does. No POLL goes while the line prints (below).

| Kind | Fields | Does |
|---|---|---|
| `hello` | — | the other end's name and protocol, then the note it gives after its name (`; files in memory, gone at the next boot` from MIND Core's `link` on a live boot, 205-LNK-0058) |
| `put` | `file` (a path on this machine), `name`, `force` | sends a file. `name` is the other end's (default: the file's own name), its directories made when missing; skipped when the other end holds the same bytes, unless `force` |
| `get` | `name`, `file` | fetches a file, checked by SHA-256 |
| `list` | `name` | a directory's listing; the top without `name` |
| `stat` | `name` | `size` and `sha256` in the result |
| `mkdir` | `name` | makes a directory and its parents |
| `move` | `from`, `to`, `replace` | moves or renames a file or a directory |
| `delete` | `name` | deletes a file |
| `rmdir` | `name`, `recursive` | removes a directory |
| `run` | `name`, `args`, `timeout_seconds` (600, at most 86400) | starts a program on the other end. Its output becomes the operation's; it completes when the program ends, with `exit_code` where the other end knows it (`null` otherwise); a fault fails it |
| `install` | `file`, `name` | puts a program into `apps/`, replacing one of the same name |
| `uninstall` | `name` | deletes `apps/<name>` |
| `log` | `from`, `max_bytes` | the end of the other end's log, 64 KiB at most unless told, from a line's beginning (800-LNK-0072). With `from`, the log from that cursor on: 0 is its beginning. `next` in the result is the cursor after it |
| `reboot` | — | restarts the other end (MIND Core: `init`'s lifecycle client for `link`). At its answer the daemon takes the machine as gone, `online` false, and says hello again once it is back, no sooner than 2 s after (100004-LNK-0052) |
| `shell` | `line`, `timeout_seconds` | one line for the other end's shell (800-LNK-0015; MIND Core: the shell's client from `init`). Its output becomes the operation's; it fails when the shell refused or failed the line. While the line runs, for 60 s at most on MIND Core, the machine is shown online and `busy`: the queue's `hello`, `log`, `list`, `stat` and `get` are done meanwhile, and everything else waits for the line's end, in its order (000-LNK-0069). A machine whose `link` is older answers nothing meanwhile, and is waited for (000-LNK-0066) |
| `replace` | `unit`; `file` (put first, as `replace/<its name>`) or `name` (one the other end holds); or `back`: true | starts the other end's service again from that file, unverified, or from its boot image (800-LNK-0016; MIND Core: `init`'s lifecycle client for `link`) |
| `key` | `names` (chords separated by spaces, QEMU's `sendkey` names: `ctrl-alt-f6 alt-0`), `pace_ms` (20) | presses the keys on the other end's machine as its keyboard would, a chord every `pace_ms` (800-LNK-0032; MIND Core: the input capability from `init`). `events` in the result |
| `type` | `text`, `pace_ms` (20) | types the text there, a character every `pace_ms`; a cancel stops it between characters |
| `pointer` | `steps` (as `mindlink pointer` takes them: `at 50 25 click`, `move 40 0`, `down … up`, `wheel 3`), `pace_ms` (20) | moves and presses the pointer there, an event every `pace_ms` (800-LNK-0035); a cancel stops it between events. `events` in the result |
| `stage` | `dir` (a release's tree on this machine), `name` (`rel`), `timeout_seconds` (3600, at most 86400; the put and the wait together) | puts a release and follows it to its end (351-LNK-0013, below) |

**`stage`** updates a MIND Core machine in one operation (351-LNK-0013).
- **The tree** is a server's as `scripts/release.py publish` lays it out: `blobs/`, `channels/`, `keys/`, `releases/`, `timestamps/`. All of it goes over the cable, so give it only what the updater reads, as `scripts/link_update.py` chooses it: an old release's blobs or a voice model cost minutes.
- **The put:** each directory, then each file, skipped when the other end holds the same bytes. `timestamps/` comes last by its name, and the updater starts when it changes. `put` in the result counts the files (`97 of 162`).
- **The wait:** the updater's lines are read from the machine's log every second, between the other operations, and become the operation's output. The machine restarts on trial meanwhile; the daemon finds it again and reads the new boot's log from its start. A restarted daemon goes on waiting. A log the other end refuses is asked again, and its last refusal stays in the result as `log_error`.
- **The end:**
  - `completed`: `[UPDATER] SLOT … CONFIRMED ON THE DISK`, of the slot this release was staged in; that line is `confirmed` in the result, beside `version`, `slot` and `trial_version`;
  - `failed`: a step `REFUSED`, the trial boot refused by `init`, a trial that fell back, or a rollback; the updater's line is the `error`. What it refuses beside the update, such as a block of the store, ends nothing;
  - `timeout`, or `cancelled`: the wait ends, and the release stays there. Its updater may still take it.
- **Refused at once,** before anything is put: a machine whose updater says it has no source and names no `data/link/<name>` (801-LNK-0044).
- When every file was there already, the verdict is looked for in the whole of the present boot's log.

`stage` reports what the updater logs. The checks of the release are the updater's (MC-12.3).

**Names on the other end** are paths below its directory: on MIND Core, `data/link/` (protocol, section 5).

**What the other end allows** decides the rest:
- MIND Core asks no word of `link.conf` (801-LNK-0044). It starts programs from `data/link/` and built-in ones by name (`netcheck`, `wifi`), and lends them the network, the Wi-Fi station and the system monitor. It takes shell lines, `reboot`, `replace` and keys. Each needs the client `init` grants `link` for it, which `init` gives today only with `dev` in `link.conf` (800-KRN-0139). A request without its client fails DENIED, and the machine's log names the client ([mindlink, "What the cable may do on MIND Core"](mindlink.md#what-the-cable-may-do-on-mind-core));
- `mindlink serve` only with `--run`.

## The API

JSON over HTTP, as Effector's:

| Call | Answers |
|---|---|
| `POST /api/v1/operations` with `kind`, `idempotency_key`, `reason`, the kind's fields and, on a cable of several, `agent_id` | the operation: 201 when new, 200 when its key was used already |
| `GET /api/v1/operations?id=<id>` | the operation, the end of its output in `result.stdout` |
| `GET /api/v1/operations`, `?status=active`, `&agent_id=<machine>` | all, or those not ended, or one machine's, without their output |
| `GET /api/v1/operations/output?id=<id>&from=<n>` | the output from byte `n`: `text`, `from`, `next`, `status` |
| `POST /api/v1/operations/cancel` with `operation_id`, `idempotency_key`, `reason` | the operation. A queued one is cancelled at once; a running one when the daemon next reaches it |
| `GET /api/v1/endpoints` | each machine on the cable: `agent_id`, `address`, `online`, `name` (its hello's name and protocol, and the note after its name where it gives one: `MIND Core link, protocol 1; files in memory, gone at the next boot`), `last_seen`, `error`, `busy` (why a machine that is online is given nothing but reads now, while its shell runs a line; else `null`), `queued`, `running`; the line's `mode`, `link` or `console` (below); for a machine that does not answer, `hello_held`: why it gets no hello now, `typed`, `printing` or `null` (below); the cable's bytes since the daemon started, `sent_bytes` and `received_bytes`; its lease, `reservation` (`null` when there is none) |
| `GET`, `POST`, `PATCH`, `DELETE /api/v1/terminal-reservations` | the lease on the machine (below) |
| `GET /api/v1/api-key` | `valid`: the key is right |
| `GET /api/v1/version` | `api_version`, `program`; `kinds`, each with its `required` fields and whether it only `reads`; `changes`, what each version brought |
| `GET /api/v1/console?agent_id=<machine>&from=<offset>&max_bytes=<n>` | the machine's console from that offset (below), or `line`'s on a cable of several: `from`, `next`, `gap`, `data` (base64), `text`, `pieces`, `offered`, `input_seq`, the line's `mode` |
| `POST /api/v1/console/input` with `agent_id`, `seq`, `text` or `data` (base64), and in `console` mode `pace_ms` (20; 0 to 1000) | `written`: true, or false when that `seq` was taken already; `mode`: `console` when it goes to the line as it is, `link` when through channel 1. 409 `link_mode` for `line` while a machine answers; 503 while the port does not open |
| `POST /api/v1/console/break` with `agent_id` and `ms` (250; 10 to 5000) | in `console` mode, `sent`: true once the break has been sent. 409 `link_mode` while a machine answers; 409 `unsupported` where the port has none (a TCP line); 503 while the port does not open |
| `GET /` | the page (below) |
| `GET /api/v1/stream` | the page's live feed, a WebSocket (below) |

**The output** keeps the last 256 KiB of each operation. Of all ended operations together, the newest 2 MiB: an older one keeps its result, its key and `output_bytes`, and its output is gone (`from` in the answer of `/operations/output` then equals `next`; the command `output` says so on stderr). The state file is written whole at each change, so what it keeps is what each change writes (800-LNK-0071).

**The API's version** is 1.3 (351-LNK-0013). A change of its fields makes a new one (MC-12.4), and `GET /api/v1/version` lists what each version brought: 1.0 is the operations, the endpoints, the reservations and the page's feed; 1.1 adds the version, the console and `--supervised` (800-LNK-0039); 1.2 adds the line's `mode`, the input written to it as it is with `pace_ms`, the break, and `hello_held`; 1.3 adds the operation `stage`.

**The console** (800-LNK-0039), for an agent's console session ([remote-serial.md](../remote-serial.md), section 4.3):
- **What it holds:** for each machine, a ring of 1 MiB with absolute byte offsets, the oldest dropped first, each piece with the time it came (`pieces`: `offset`, `time_ms` on the host's clock). It is kept in memory only.
  - **Channel 1's output:** read from the machine between operations, every 250 ms while it offers its console. A machine that refuses channel 1, as MIND Core does outside `link-console` (800-LNK-0019), is not asked again until it says hello again: `offered` is then false.
  - **The bytes outside frames:** a boot's lines before `link` answers, or a console beside the link on one UART. They are read between exchanges too. On a cable of several machines they go to a console of their own, `line`.
  - **As they come** (100004-LNK-0052): while an exchange holds the line, its wait reads them, and they are shown without waiting for it: a console's line once it has paused for 50 ms, and a frame's bytes, damaged or not, at the zero that ends them.
  - **What the port held from before it opened**, as an adapter or Windows' driver may (990 bytes of an hour-old boot on the H5, 100004-MOB-0004), is not shown. Whatever the port gives at once when it opens, until it has been quiet for 100 ms or for at most 1 s, is dropped. The daemon's log says how many bytes, once each time the port opens, and the line counts as printing (below), since they may be a boot's lines.
- **Reading:** from any offset. One already dropped answers from the oldest kept, with `gap` the bytes lost.
- **Input:** up to 4 KiB a call. A `seq` that is not higher than the last taken is not written again (MC-7.5), and the answer says `written: false`. While a lease holds the machine, only its holder's input is taken (`reservation_not_held`).

**A line no machine answers** (800-LNK-0043), such as a board's U-Boot prompt before MIND Core runs:
- **The mode.** The line is in `console` mode while no machine on it answers `hello`, and in `link` mode while one does. `GET /api/v1/endpoints` and the console's answer say which.
- **Its console** is the machine's on a cable of one, and `line` on a cable of several.
- **Input** to it in `console` mode is written to the port as it is:
  - in order, `pace_ms` after each character (default 20 ms: U-Boot at 115200 drops a pasted line without it);
  - with the same `seq` rule and lease rule as above. On `line`, every lease on the cable holds it: a session types there only when it holds each lease that is held.
- **A break,** `POST /api/v1/console/break` with its length in `ms`, goes after the input before it:
  - Linux holds the line with `TIOCSBRK` and lets it go with `TIOCCBRK`; Windows with `SetCommBreak` and `ClearCommBreak`;
  - a TCP line has none: 409 `unsupported`. A pseudo-terminal takes the call and sends nothing.
- **No hello while it is typed on.** From an input or a break until 60 s after the last one, the daemon says no `hello` on the line, since U-Boot would take a frame's bytes as typed. So:
  - a machine booted from the prompt is found up to 60 s after the last key;
  - before the first key, the daemon's hellos may have left bytes at the prompt: Ctrl-C clears U-Boot's line.
- **No hello while the line prints.** A machine that does not answer gets no `hello` while the line has carried bytes outside frames within the last 3 s. The hellos start again once it has been quiet that long. So:
  - U-Boot's countdown, which prints each second, is not stopped by a frame. Nor does a frame's `0x1B` or `s` land in the loader's `ESC OR S WITHIN 1 S: A SAFE START` window, which follows its own line, or among a boot's lines;
  - a hello sent in the moment before a board starts to print may still reach its firmware;
  - a line that never stays quiet for 3 s gets no hello at all: its machine is found once it does;
  - on a cable of several the rule is the line's, as its bytes outside frames are no one machine's;
  - a machine that answers needs no hello: what text on its line means for it is below.

  `hello_held` in `GET /api/v1/endpoints` says why a machine that does not answer gets no hello now: `typed`, `printing`, or `null`. The daemon's log says when a hold begins and when it ends, once each.
- **What counts as printing** (100004-LNK-0052): a run of bytes that is no frame and holds two characters or line ends at least, but not one that begins as a frame does, its version after COBS's first byte. So a damaged frame, or a byte of noise on an RS-485 line, holds nothing back and costs a try again, as before; it is still shown.
- **A restart is noticed by what the line carries** (100004-LNK-0052). On a cable of one, the line is the machine's: text outside frames while the machine answers is taken as its restart, or its firmware holding the line. A board's console UART carries its kernel's last lines at a restart (`MIND CORE KERNEL: init (PID 1) ASKED TO RESTART THE MACHINE`), then the firmware's.
  - The machine is then taken as gone at once: `online` false, the line in `console` mode, and the hellos held while it prints, as above. The daemon's log and the machine's `error` say `the line prints outside frames: the other end restarted, or its firmware holds the line`.
  - A `reboot`'s answer does the same, with no hello for 2 s, while the old `link` may still answer (MIND Core's restarts 500 ms after its answer).
  - So U-Boot's countdown on such a line comes in `console` mode, and `stop` typed there reaches the prompt with the default `--tries`.
  - On a cable of several, text is the line's and no one machine's: it takes no machine as gone between exchanges.
- **No frame while the line prints** (100004-LNK-0052):
  - no POLL goes while the line has printed within the last 3 s;
  - a request is not sent again once text came where its answer was due: the exchange ends there, and the machine is taken as gone, `the line printed outside frames where an answer was due …; nothing more was sent`. Before, a POLL was tried up to 8 times, some 25 s at 115200, through a board's firmware, and the new `link` answered one of the tries;
  - no frame goes once the line has been typed on, checked again as each frame goes, so a hello already on its way when the first key is taken stays back.
- **A restart that prints nothing** is told by POLL's answer, which carries the other end's uptime since the protocol's additions of 2026-11-29 (100004-LNK-0052):
  - one lower than the last POLL's since the machine's hello takes the machine as gone, as text does: `the other end restarted: its uptime went back from <a> ms to <b> ms`. A hello follows once the line is quiet;
  - it is looked at with each POLL, so between operations, after 2 s of quiet;
  - a slave from before answers POLL empty. No restart is judged by that, and there a restart that prints nothing and answers again within a request's tries, as a machine on RS-485 may, is still not noticed.
- **While a machine answers** (`link`), input to `line` and a break are refused, 409 `link_mode`, "the link's frames share this line": a frame and typed bytes must not mix. A machine's own console still takes input through channel 1. Typed bytes still waiting when a machine starts to answer are dropped, and the daemon's log says so.

**Cancel** stops a put or a get between frames. It stops a running program with STOP, where the other end can: MIND Core's `link` does, through the loader (800-KRN-0138). Where it cannot, the cancel is recorded as `cancel_error` and the program goes on.

## The command line

```bash
effector485 submit put file=build/app.elf name=apps/app.elf --key LNK-app-1 --reason "LNK 800-LNK-0011: the app" --wait
effector485 submit run name=apps/app.elf args="--self-test" --key LNK-app-run-1 --reason "LNK: the app's self-test" --wait
effector485 submit log from=0 --key LNK-log-1 --reason "LNK: the log after the test" --wait
effector485 list --active
effector485 cancel e485-6ad7cdb8-7 --key LNK-cancel-1 --reason "LNK: wrong build"
```

- **Fields** are `name=value`. `true`, `false` and the numbers of `timeout_seconds`, `from` and `max_bytes` are taken as such.
- **`file`** is made an absolute path, since the daemon's directory is not the caller's.
- **`--wait`** prints the output as it comes and ends with the operation:
  - exit status 0 when it completed;
  - the program's exit code when it is known and not 0;
  - 1 otherwise.
- **`--at <host:port>`** or `EFFECTOR485_AT` names the daemon, and `--key-file` or `EFFECTOR485_KEY_FILE` its key.
- **`--agent <machine>`** or `EFFECTOR485_AGENT` names the machine on a cable of several, for `submit`, `reserve` and `list`.

## Reservations

Several agent sessions share one cable. A job of many steps, such as a slot update (some 100 `put`, then a trial restart), takes a **lease** on the machine, so that no other session's `reboot` or `replace` lands in the middle of it. Task: [800-LNK-0021](../../issues/800-LNK-0021-effector485-reservations.md).

- **One lease at a time on each machine.** It has:
  - `session_id`: `R-` and 8 characters, given by the daemon;
  - `pin`: 12 characters, answered once, when the lease is taken;
  - `owner`, free text such as a track's code, and `reason`, required; everyone sees both;
  - `created_at` and `expires_at` (Unix seconds), `remaining_seconds`, `duration_minutes`, `renewal_attempts`.
- **Its term** is 1 to 60 minutes. A renewal sets its end to now plus the term, as often as the work needs: the term is there so that a forgotten lease frees itself, not to limit the work. At its end it ends by itself, and the daemon's log says `the reservation R-… of <owner> ended: expired` (or `released`).
- **What waits.** While the lease lasts, another session's `reboot`, `run`, `shell`, `install`, `uninstall`, `replace`, `put`, `stage`, `mkdir`, `move`, `delete` and `rmdir` stay queued, wherever they write. Each keeps its `queue_position` and shows why, in the API, the feed and the page: `waiting: {"code": "terminal_reserved", "message": "the machine is reserved by EFF (…) until 05:30:00 UTC (R-…)"}`.
- **What passes:** `hello`, `log`, `list`, `stat` and `get` from anyone, and every operation of the holder's. The daemon starts the first queued operation that may run, so these overtake the ones that wait. A program started before the lease is still followed to its end.
- **The holder's operations** carry the headers `X-Effector-Reservation-Session` and `X-Effector-Reservation-Pin`; the API shows the session as their `reservation_session_id`. A submission naming a lease that is not held (expired, released, or with a wrong PIN) gets 409 `reservation_not_held`, unless its idempotency key was used already: then it answers that operation.
- **It outlives a restart:** the daemon keeps it in `reservation.json` beside `operations.json`.

| Call | Answers |
|---|---|
| `GET /api/v1/terminal-reservations` | `{"reservations": [<the lease>]}`, empty when the machine is free; never the PIN |
| `POST` with `duration_minutes`, `reason`, `owner` | 201 `{"reservation": …, "pin": "…"}`; 409 `terminal_reserved` with the lease that is held; 400 for a bad term or no reason |
| `PATCH` with `reservation_session_id`, `reservation_pin`, `duration_minutes` (default: the lease's own term) | 200 `{"reservation": …}`; 409 `reservation_not_held` |
| `DELETE` with `reservation_session_id`, `reservation_pin` | 200 `{"status": "released", "reservation": …}`; 409 `reservation_not_held` |

`PATCH` and `DELETE` take the session and the PIN from the two headers as well.

```bash
export EFFECTOR485_RESERVATION=$(effector485 reserve --minutes 30 --owner EFF --reason "EFF 81-mindcore-04: slot B")
effector485 submit put file=rel/kernel name=rel/kernel --key EFF-put-1 --reason "EFF: slot B, the kernel" --wait
effector485 renew --minutes 30
effector485 submit reboot --key EFF-reboot-1 --reason "EFF: slot B, the trial restart" --wait
effector485 release
```

- **`reserve --minutes N --reason R [--owner O]`** prints `SESSION:PIN` alone on its first line, and the lease's end on stderr.
- **`submit … --reservation SESSION:PIN`**, or `EFFECTOR485_RESERVATION` without the flag, sends the two headers; `cancel` sends them too.
- **From WSL to `effector485.exe`,** pass the flag. WSL hands a variable to a Windows program only when `WSLENV` names it, so `EFFECTOR485_RESERVATION` alone does not arrive (or set `WSLENV=EFFECTOR485_RESERVATION`). Without it, your own operations wait behind your own lease.
- **`renew [SESSION:PIN] [--minutes N]`** and **`release [SESSION:PIN]`** take the lease from there when it is not given.
- **`reservations`** lists the lease: session, owner, reason, end, seconds left.

**How it differs from the Effector server's reservations** ([docs/effector.md](../effector.md), rule 3), on purpose (EFF's request, 2026-10-23):
- the server refuses other sessions' operations with 423; here they wait in the queue, saying for whom and until when;
- the server's lease has no reason; here the reason is a field of the lease, shown to everyone.

## The page in a browser

Open the daemon's address, `http://127.0.0.1:8485/`, in a browser on the same machine. Task: [800-LNK-0017](../../issues-done/800-LNK-0017-effector485-page.done).

- **What it shows, live:** the cable's other end (online, its name, when it last answered), the lease (who holds the machine, why, until when), the bytes sent ↑ and received ↓ since the daemon started with the speed each way over the last seconds and how busy the line is, the queue, the newest 200 operations with the reason each waiting one waits, and the output of the one clicked as it comes. The address keeps the operation followed (`#<id>`), so a reload or a link shows it again.
- **Its buttons:** `hello`, the log (new since the last read, or all of it), the shell's `ip`, `netstat -i` and `ps`, a shell line, a program with arguments, a directory's list, a service replaced or put back, and a reboot. Each is an operation like any other, with its own idempotency key and the reason typed on the page. Those that change the machine ask first.
- **The console** (800-LNK-0039): `show` puts the machine's console in the output pane, read every half second from `/api/v1/console`. A line typed beside it goes to `/api/v1/console/input` with a carriage return and a number that grows across reloads.
  - **In `console` mode** (800-LNK-0043) the pane says so, and its typing goes to the line as it is: on a cable of several, `show` then shows `line`. An empty line sends the carriage return alone, which stops the countdown of firmware that stops on any key. The boards' U-Boot from `scripts/board_uboot.sh` (MOB, main task 100004) is to stop only on the typed word `stop` (`CONFIG_AUTOBOOT_KEYED`): there, type `stop`. `^C` sends Ctrl-C, and `break` a break of 250 ms.
- **The feed** is a WebSocket at `/api/v1/stream`. Its messages are JSON: `hello` (whether the key is needed), `traffic` (every second: `sent`, `received`, the daemon's clock `ms` and `baud`; read with no lock), `links` (at least every 2 s: the machines on the cable, each with its lease as `reservation`), `ops` (when the list changes, each with its `waiting`) and `output` (for the operation the page follows with `{"follow": "<id>", "from": <byte>}`).
- **The cable comes first.** A feed never waits for the daemon's state: when the queue's worker holds it, the feed skips that turn. The feed holds it only to copy a few fields and at most 48 KiB of output, and writes to the browser afterwards. A browser that stops reading for 2 s is dropped, and at most 8 pages are served at once.
- **The key.** With `--key-file`, the page asks for the key once. It keeps it for the tab (`sessionStorage`), sends it in `X-API-Key` with each call, and as the feed's first message.
- **Other sites are refused.** A call whose `Origin` is not the daemon's own address gets 403. So does a call on a loopback address whose `Host` is not a loopback name with the daemon's port. Another site open in the same browser therefore cannot start operations or read the feed.

## Tests

`tools/mindlink/tests/effector485.rs` drives a daemon against `mindlink serve --run` over a pseudo-terminal, through:
- a batch of put, mkdir, move, list, run with its output and exit code, and log;
- an idempotency key used twice, which runs the program once;
- a cancel that stops a running program;
- a restarted daemon that keeps its results and keys;
- the page, the feed following a program's output to its end, eight pages that never read while operations go on, a ninth page refused, the key asked by the feed, and calls from another site or host name refused;
- a lease: a second one refused, another session's `mkdir` waiting while a `log` passes and the holder's own run, wrong PINs refused, the lease kept across a restart and shown in the feed, and the waiting `mkdir` run once the lease is released. A unit test in `ops.rs` ends a lease at its time and reads `reservation.json` back.
- two machines on one cable (800-LNK-0026), `mindlink serve --address 1` and `--address 2` on a simulated shared line ([common/mod.rs](../../tools/mindlink/tests/common/mod.rs)): both online, a submission naming no machine refused, each `put` and `list` reaching its own machine alone, a lease on `link-1` holding back its `mkdir` while `link-2`'s runs, the lease refused for `link-2`, and the held `mkdir` run once it is released. A unit test in `ops.rs` keeps each machine's queue and lease apart, and marks `lost` the operations of a machine the daemon no longer serves.
- a line no machine answers (800-LNK-0043), a fake U-Boot on a pseudo-terminal that echoes and prints `=> `:
  - `console` mode in the endpoints and the console;
  - Ctrl-C and `version` written as they are, 20 ms apart, and nothing of the daemon's after them; the same `seq` twice written once;
  - a non-holder's input and break refused while a lease is held, the holder's taken, and a break of 100 ms answered on the pseudo-terminal;
  - with `mindlink serve` answering: `link` mode and a break refused; on a cable of two with one answering, input to `line` refused;
  - on a TCP line with none answering: input to `line` written, a break answered `unsupported`;
  - while the fake U-Boot prints a countdown line every 500 ms for 5 s, no frame reaching it and `hello_held` `printing`; a hello no sooner than 2.5 s after its last line, and within 3 s and a round.
- a board that restarts (100004-LNK-0052), a stand-in on a pseudo-terminal whose `link` answers HELLO, POLL and REBOOT, and whose restart prints its kernel's lines, the SPL's, U-Boot's 2 s countdown, which `stop` stops at a prompt that takes `boot`, and the loader's 1 s window, then answers again. With a try of 3 s:
  - a `reboot`: offline at its answer, the countdown shown within 0.5 s of its coming, nothing sent into the firmware, and the board found again by itself, the hello 3 s after the boot's last line;
  - its own restart: offline within 1 s of its kernel's lines, nothing sent, found again;
  - silent until the next frame, a POLL, then the SPL's line while its answer is due: the line shown within 1 s, long before the try ends, and the POLL not sent again;
  - `stop` typed at the countdown: the prompt, then `boot`; the board got only those bytes.
- bytes the port gives at once when it opens, on a TCP line whose other end sends 860 bytes as it accepts: dropped, said once in the log, and the first hello 3 s after.
- a restart told by the uptime (100004-LNK-0052): the stand-in board restarts with no line and answers at once. With POLL's uptime the daemon says `its uptime went back` once and finds boot 2; with POLL's answer empty, as from a slave from before, it judges nothing and the machine stays online as boot 1.
- a release staged (351-LNK-0013), with a log the test writes line by line: the tree put whole, another operation done meanwhile, the other end and the daemon both restarted while it waits, and the confirmation read from the new boot's log, a line written in two parts read as one; the same release again ended by the verdict already in the log; a refusal as the error; a cancel and the limit, which leave the release; an updater without a source, where nothing is put. What the updater does itself the QEMU suite `cable` shows: release 7 put and followed by one `stage` to its confirmation in slot A.
- a read-only volume (100004-LNK-0053): the stand-in board refuses MKDIR with READ_ONLY, and both `mindlink mkdir` and a `mkdir` operation say `the other end's volume is read-only (code 10)`, the daemon still online.

  Unit tests in `console.rs` pace the typed bytes, share the input's numbers, tell when the line last printed outside frames, and tell a console's text from a damaged frame and noise.

`scripts/host_tests.sh` runs it. It says nothing about a real cable or a MIND Core machine (MC-12.1); [800-LNK-0011](../../issues-done/800-LNK-0011-effector485.done) records what has run on them.
