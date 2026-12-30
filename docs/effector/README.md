# Effector agent development

The [contract](protocol.md) describes the native ConfigAgent wire subset and
the exact source/live server revisions reviewed. MIND's runtime agent is
still [750](../../issues/750-effector-agent.md); these files are not evidence
that a MIND machine is remotely manageable yet.

## The two services and what each holds

The agent is two boot services on the network path of Appendix B.6
([750](../../issues/750-effector-agent.md)). They talk only through
[`idl/effector.wit`](../../idl/effector.wit) 1.5, which `effector_gw` serves.
The grants below are those of
[750-KRN-0119](../../issues-done/750-KRN-0119-boot-images-and-grants-for-effector.done),
0120, 0121 and 0153, and the table below "As boot services" says which slot
holds which. Those not built yet (the reboot badge, the test account) are
marked as later.

**Only in the development and maintenance modes** (the maintainer's decision
of 2026-10-21, [750-EFF-0013](../../issues/750-EFF-0013-development-and-maintenance-modes.md)).
The agent exists to manage every aspect of the OS during development. Its
authorities are therefore the widest any remote party gets. Outside these two
modes, `init` starts neither service and makes none of the grants below, so
there is no session, no flow and no gateway to attack. A mode is turned on
explicitly: by the operator, by a word written with the disk or by a command
confirmed at the local console, or by the Mind through the same switch when it
needs help from outside (MC-8.1, MC-12.6). It holds across reboots until it is
turned off. Inside a mode, the policy and the gateway's audit below still bound
every request. `init` does this since 750-KRN-0143.

| Service | Holds | Parses | Never holds |
|---|---|---|---|
| `effector`, the session | one `netpolicy` flow to the configured server; a `tls` client (`connect-pins`); a `parse` client; `rtc`; a read-only `vfs` view of `data/effector/` (the owner's configuration); its private directory `system/effector/` (the AgentToken, the agent ID, the ACK journal); the gateway's endpoint with the session badge | only HTTP framing: heads and JSON bodies go to `parse` (MC-11.11, [airlock](../network/airlock.md)) | any local authority: lifecycle, the log read badge, writable files outside its private directory, the updater, the reboot badge, the screen |
| `effector_gw`, the gateway | a lifecycle client limited to named services ([750-KRN-0121](../../issues-done/750-KRN-0121-a-lifecycle-client-for-named-services.done)); the log read badge; `sysinfo`; a `vfs` client writable in `data/effector/` (the audit) and `data/apps/` ([750-KRN-0120](../../issues-done/750-KRN-0120-writable-scopes-for-a-service.done)) and in the delivery root; read-only clients for the policy's roots and `log:`; a client of `updater` without the channel ([750-UPD-0020](../../issues/750-UPD-0020-the-gateways-client-of-the-updater.md)); `init`'s reboot badge; screen capture; later the test account's spawn right (501); its private directory `system/effector_gw/` | nothing from the network: only typed requests, checked by the generated decoder (MC-2.4), and the owner's [policy](policy.md) | the network, `tls`, `parse`, the device key, the AgentToken |
| the shell (the owner) | the gateway's endpoint with the owner badge: `reload-policy`, `audit`, `status` | — | — |

**If `effector` is taken over** (a parser or framing bug, a hostile answer it
mishandles): it can send the gateway any typed request with any origin. The
gateway still allows only what the policy names, audits it, and holds the
rest. What it gains is what the policy lets leave the machine, the session's
own token (so it can speak to the server as this agent) and the network flow
the policy line gives it.

**If the server, or whoever holds its key and the token, is hostile:** the
same as a taken-over `effector`, within the policy. The pinned certificate
keeps another server from posing as it; it does not make the server's
requests safe. Every request names its command, initiator and reason in the
audit before it runs.

**If `effector_gw` is taken over:** it holds the local authorities above, so
it is the agent's trusted part. Its exposure is small on purpose: no network,
no parser of outside bytes beyond the generated IDL decoder and the policy
file the owner wrote.

**What leaves the machine:**

- the heartbeat: the agent's ID, host name, architecture and version;
- telemetry every 30 s (750-EFF-0014): processor load, memory, uptime, the
  boot services' states, PIDs, processor time and memory, the volumes' space,
  the network cards' links and addresses, the count of commands answered;
- each request's result, bounded and without credentials;
- files, logs and screens the policy names, up to `max-bytes`.

The AgentToken, the device key, the journals, the policy and the audit never
leave it: the gateway refuses `data/effector/`, `data/apps/` and `system/` as
sources, and the session never reads them for the server.

**Recorded locally:** one audit line per request in `logd` and in a bounded
`data/effector/audit` (`effector_gw/src/audit.rs`), written before the reply;
if it cannot be written, the request is refused (MC-10.6).

## Local protocol fixture

Run its host tests from the repository root:

```sh
python3 tests/effector_server_test.py
```

Python 3.10 or later and the `openssl` executable are required. Python imports
only its standard library. OpenSSL generates a fresh, one-day test certificate
and key in a temporary directory; no private keys or third-party fixtures are
committed. Each server has a different certificate for wrong-pin tests. The
test uses TLS 1.3 and binds only `127.0.0.1`; sandboxed test runners must allow
loopback sockets. Linux was tested on 2026-10-15. macOS and Windows/MSYS2 are
not yet checked, and the QEMU agent suites do not exist yet.

The host controls the fixture through its Python object, not through a
network administration endpoint:

```python
from effector_server import EffectorFixture

with EffectorFixture() as server:
    command = server.queue("mind-test", "collect_logs", {"path": "log:/boot0001.log"})
    server.inject("/api/commands/ack", "ack_500")
    # Start the guest with server.url, server.leaf_pin and its test-only token.
    # Inspect server.operation(command), server.requests and server.uploads.
```

Import the module from `tests/` (as `qemu_smoke.py` does for its sibling
helpers). A standalone foreground fixture is also available:

```sh
python3 tests/effector_server.py --port 8443
```

It prints its base URL, certificate path and public leaf hash; its deliberately
public test token is `mind-effector-test-token`. Never reuse a production token
in this fixture. Interrupt the foreground process to close it and remove its
temporary key. QEMU user networking reaches host loopback as `10.0.2.2`; the
certificate has SANs for that address, `127.0.0.1` and `localhost`.

`queue`, `redeliver`, `operation`, `publish`, `requests`, `uploads` and
`deployment_results` are the control/observation interface. Faults consumed
once by a route are `delay` (0–5 seconds), `drop`, `redirect`, `ack_500`,
`unknown_fields`, `cut_stream` and `cut_download`. Queue an unknown action to
test denial. A second fixture supplies another certificate/key. Records keep
method, path, status and the fault name, never authorization headers or bodies.

Bounds: 16 concurrent sockets, five-second request I/O timeouts, eight agent
records, 128 commands/results, 16 published and 16 uploaded files (1 MiB each),
64 KiB JSON requests, 4096 recent request records. Hitting a command/file limit
fails explicitly. `requests` is a rolling observation window, not a durable
audit journal. The fixture models one execution slot and activation. It omits
production queue deadlines, reservations, artifact persistence, the installer,
operator API and native binary publication; they remain real-server checks.

The host suite covers real HTTPS framing/authentication, origin prefix,
connection reuse, heartbeat independent of a delayed poll, activation/busy
gates, unknown commands, string-valued ACK, ACK failure/retry, redelivery,
SSE wakeup/cut/EOF, file ownership/hash/cut, packages, redirects, another
certificate, strict JSON and size bounds. It tests the fixture, not an
as-yet-unwritten MIND client. No real endpoint is registered by these tests.

## Running the session (750-EFF-0006, first slice)

`effector` is the session service's first slice. Since
[750-KRN-0119](../../issues-done/750-KRN-0119-boot-images-and-grants-for-effector.done)
(ABI 16) it and `effector_gw` are boot images that `init` starts only in the
development or maintenance mode (`data/mode.conf`, 750-EFF-0013); no program
runs by their names. It heartbeats, polls, hands the actions below to
[`effector_gw`](../../issues/750-EFF-0007-gateway-service.md), whose owner's
policy decides each, answers any other command `denied`, journals each answer
before its ACK, and sends telemetry every 30 s.

**Files.** The owner's are in `data/effector/`, which the session reads through a read-only scope; its own are in
its private `system/effector`:

| File | Written by | Contents |
|---|---|---|
| `effector.conf` | the owner | `effector-config 1`, then `server https://HOST[:PORT][/PATH]`, one or two `pin leaf:HEX` or `pin spki:HEX` (current, next), and optionally `name` (the certificate's name, default the host), `address A.B.C.D` (needed when the host is a name), `hostname` (default `mindcore`), `token none` for a server that asks no agent token, and `restart-after S` (30–3600 s, default 300: with no answer from the server for that long the agent ends itself, so that `init` starts it again with new clients of `tls` and `parse`, 801-EFF-0028; the flow grant stays the one taken at boot). Any other line refuses the file (`effector/src/config.rs`) |
| `token` | the owner | the native AgentToken, one line; never printed. An operator API key is not a token. Not read when `effector.conf` says `token none` (contract 1.1: a server with `security.mode=disabled`) |
| `token` → `system/effector/token` | the agent | moved from `data/effector/token` at the first start; the owner may then remove the copy |
| `agent_id` | the owner (optional), in `data/effector` | the agent's ID the server knows (1–64 of `[A-Za-z0-9_-]`): taken at a start that finds none in `system/effector`, so a disk written afresh keeps it |
| `agent_id` | the agent, once, in `system/effector` | the owner's, or `mind_` and 16 hex digits from the random source |
| `journal` | the agent, in `system/effector` | `effector-journal 1`, then one line per answer, appended and flushed before its ACK, and a `done` line once it needs no more ACK (`effector/src/journal.rs`); compacted through `journal.new` on ordinary starts, or after explicit trial confirmation (801-EFF-0038) |
| `artifact` | the agent, in `system/effector` | the screenshot or log of the answer waiting for its ACK, after a line naming its command, size, SHA-256 and when its run time ends (750-EFF-0025); removed once acknowledged |
| `executed` | the agent, in `system/effector` | the count of commands answered, kept across restarts for telemetry |

**The network policy line** (`netpolicy add`, which asks the user, 108): the
program name `effector`, the server's address and port, a term and volume for
a long-running service, e.g. `effector 203.0.113.7 tcp 443 31536000 10000000000`.
- **The grant lasts until the next boot.** `init` takes the grant once at the first start and keeps it for every restart (MC-3.13).
  - **A line added later:** if the policy named nothing for `effector` at the first start, `init` looks at each later start whether a line names it now, and then takes the grant and keeps it as if given at the first (801-KRN-0250: `[INIT] effector: A NETWORK GRANT AT THIS START, FROM A LINE THE POLICY GAINED SINCE ITS FIRST`). As the agent without a grant ends itself every 31 s for `init` to start it again, a line added while the system runs reaches it within about 31 s, with no restart of the machine. The updater is treated the same at its next start.
  - **A spent grant** is not renewed at a restart: renewing it would multiply the line's budget (MC-3.13).
- **When its term or volume runs out,** the session is refused (`Denied`) until the machine restarts. So the line's term and volume must cover the whole time the mode is on.
- **Several lines for `effector` share the smallest term and volume of them** (`docs/network/policy.md`).

**Run.** The owner writes `development` or `maintenance` in `data/mode.conf` and restarts the machine; `init` starts
`effector_gw`, then `effector --service`. `svc restart effector` restarts the session; `rm data/mode.conf` and a
restart end it. It prints one line per event (`CONNECTED`, `DENIED`, `ACK … ACCEPTED`, `REPEATED`, refusals), read
with `dmesg -s effector`; the token never reaches the log. A stop by `init` sends no `shutting_down` heartbeat yet.

**Against a real server** (750-EFF-0012): `MIND_EFFECTOR_LIVE=DIR tests/qemu_smoke.py --suites effector-live` puts
`DIR`'s `effector.conf`, `token` (if any) and `agent_id` on the guest's disk with the maintenance mode and the network
policy line for the configured address, and watches the session for `MIND_EFFECTOR_LIVE_SECONDS` (default 120). It
is not in CI.

**How it behaves:**

- One HTTPS connection to the pinned server (`tls.wit` 1.2 `connect-pins`),
  reconnected with back-off from 1 to 30 s. Ordinary requests are bounded by 10 s
  of silence: long enough for TCP to resend a segment lost twice on a lossy
  Wi-Fi (1 + 2 + 4 s), so a burst of loss slows a heartbeat instead of costing
  a new connection. Incoming files use the separate bounds below; synchronous
  downloads still delay heartbeats (the independent-heartbeat request remains open).
- Heartbeat every 1.5 s, before anything else in the loop; poll at least every
  10 s, at once again after a command or an accepted ACK (the server hands one
  command a poll), with `at_capacity=1` while an answer waits for its ACK, so
  the server holds new commands instead of delivering one that would be
  refused: it delivers each command only once.
- A command is journaled with its answer, then the answer is sent; an ACK the
  server failed is retried with back-off; after a restart the saved answers are
  sent again, never run again, and a redelivered command gets its saved answer.
- On a trial boot, recovery reads the previous slot's journal without renaming,
  deleting or rewriting either journal file. Heartbeat and telemetry continue;
  polling, commands and saved ACKs wait for an explicit `init::boot` confirmation,
  checked every two seconds independently of a pending update. A refused,
  deciding or unavailable answer never releases this hold. Confirmation repairs
  and compacts the journal before replay resumes; failed maintenance keeps the
  hold. A new-only recovered journal is promoted before being rewritten, and
  an I/O error never means an empty history. A foreign-machine identity or a
  missing required private identity/token is refused on trial without migrating
  fallback files; explicit `token none` still needs no private token. This is
  the implemented 801-EFF-0038 path, with native rollback validation still pending.
  On an ordinary boot, a readable journal whose maintenance fails still supplies
  its saved answers. Heartbeat and the existing unjournaled command/refusal/reboot
  path continue; appends, done lines and artifact removal stay disabled until
  recovery on another start. For an `Io` or `NotFound` error opening `journal.new` at runtime
  during eviction, a [verified retry on the same boot](protocol.md) can
  restore command handling (100005-MOB-0092). The command itself never
  runs again during this retry.

**As boot services** (2026-10-22; `init` starts them since 750-KRN-0119): `init`
starts both with `--service` in the development or maintenance mode
(750-KRN-0119, 0143). Started any other way, `effector_gw` serves nothing and
says so. The slots and badges are one table in `libmind/src/effector.rs`
(`mind::effector`):

| Service | Slot | Holds |
|---|---|---|
| `effector --service` | `SLOT_RTC` (2), `SLOT_TLS` (20), `SLOT_PARSE` (28), `SLOT_NETWORK` (18) | as the program |
| | `SLOT_FILE` (7) | a reading client scoped to `data/effector/`: `effector.conf` and the token the owner leaves |
| | `SLOT_VFS` (3) | its private `system/effector`: the token (moved there at the first start), `agent_id`, `journal` |
| | `SLOT_GATEWAY` (4) | its client of `effector_gw`, badged `BADGE_SESSION` (1) |
| `effector_gw --service` | `SLOT_SERVICE` (1) | its endpoint: `BADGE_SESSION` for actions, `BADGE_OWNER` (2) for the shell's `status`, `reload-policy`, `audit`; any other badge is refused |
| | `SLOT_READER` (5) | a reading client of the volumes: `data/effector/policy`, the policy's file roots, `log:` |
| | `SLOT_FILE` (7) | the writable scopes of 750-KRN-0120, for deliveries |
| | `SLOT_VFS` (3) | its private `system/effector_gw`: the audit file (`audit`, then `audit.old` beyond 256 KiB) |
| | `SLOT_SYSINFO` (10), `SLOT_LIFECYCLE` (11), `SLOT_LOG` (12) | the counters, the services (750-KRN-0121's limited client), the log ring |
| | `SLOT_DISPLAY` (15) | the compositor's client (750-KRN-0153): the screen, which the compositor marks with its red dot while it is captured |
| | `SLOT_UPDATE` (35) | the updater's client badged `BADGE_UPDATE_GATEWAY` (751-KRN-0185): a developer's release handed over and applied, and the updater's view; the updater answers it only while the owner's `remote-update` is on |

A grant `init` does not give makes the requests that need it fail; without
its private directory the gateway cannot write an audit line, so it refuses
every request (MC-10.6).

**Not done in this slice** (each stays in its task):

- packages, the system update from the owner's channel and the test account's scripts
  (750-EFF-0008, 0009, 501): those commands are still denied;
- for a developer's release (751-EFF-0023), the heartbeat's `update` field and the mark's red while `remote-update` is
  on;
- a `shutting_down` heartbeat when `init` stops the session;
- the wake-up stream (SSE): polling only, as the contract allows a first slice;
- the heartbeat's `programs` list is empty: the server's MIND programs come from
  its `programs-mindcore` configuration;
- a `cancel_command` the server sends while an answer waits for its ACK (it
  may, even with `at_capacity=1`) is not answered and expires on the server;
  the command it names was already answered `denied`;
- the ten-minute online check beside stalled cards (550-NET-0032), and the
  device key as a client certificate (`connect-pins` cannot send one).

**`collect_file`** (2026-10-22) goes through the gateway:
- **The order.** The session parses the command's payload (`path`, `max_bytes`) and asks `effector_gw` to open the file. The owner's `collect` roots and `max-bytes` decide, and the gateway audits.
- **The upload.** The session uploads the bytes, read from the gateway in 32 KiB pieces, to `/api/commands/file` with their SHA-256. A 201 makes the answer `completed`.
- **The answer.** A refusal or failure is `failed` with the gateway's reason (`denied`, `no-policy`, `bounds`, `upload`, …).
- **Run once.** A command runs once, only if it was never saved before. A redelivery gets the saved answer.
- **The journal** holds `completed` and `failed-<reason>` beside `denied` and `expired`.
- **Logs** come from `log:` paths (`log:/bootNNNN.log`) through the same action, as the server's MIND boundary expects.

**The other actions** (2026-10-22, contract 1.2), each decided by the owner's policy and audited by the gateway:
- **`screenshot`** (`screen on`): the gateway takes the compositor's copy of the screen, shrinks it to fit 1280x800 and
  writes a PNG (`effector_gw/src/png.rs`); the agent keeps it in `system/effector/artifact` and sends it inline in the
  ACK as base64, as the server's other agents do.
- **`collect_logs`** (`log ring`, or a `collect` root): the system log or a file, inline as text the same way.
- **`deliver_file`** (`deliver ROOT`): downloaded from the server straight into the gateway, which checks the size and
  SHA-256 before the file takes its name under the root (750-KRN-0120's scope).
  - **Since contract 1.3** (750-EFF-0021), the gateway then reads the file back under that name.
  - **The answer's `stdout`** is `delivered PATH SIZE SHA256` as read. It is kept in `system/effector/result` until the
    server takes it.
- **Incoming downloads** (801-EFF-0037: `deliver_file`, `update_agent`, and deployment packages):
  - at most five HTTP attempts, with 1/2/4/8-second pauses after transport loss, inside the same gateway origin's
    execution deadline; a new pinned TLS connection after a cut;
  - 10-second header-idle/send/connection bounds and a 60-second body-idle bound, all capped by the execution deadline;
  - `Range: bytes=N-` starts at the last successful gateway write, in 32 KiB pieces. An incomplete local piece is
    fetched again. A failed or unanswered gateway write is terminal, since its persistence is uncertain;
  - the first response must be `200` with the exact full length; a continuation must be `206` with the exact start,
    end, total and remaining length. Coding, chunking, `200` after a nonzero range, `416` and inconsistent ranges
    are refused, without falling back to a full download. The gateway/updater still checks the original whole SHA-256
    and size before commit; resumption is within one command and live gateway handle, not across a process restart;
  - the log names each resumed offset and the final phase/offset/cause. Authenticated received bytes refresh local
    server liveness; empty polls do not. Transport exhaustion is reported as `io`, an elapsed execution term as
    `expired`, and size/range mismatch as `digest`, instead of the old generic `upload`. This does not send heartbeats during the synchronous transfer or establish
    radio stability. The command's queue expiry and its execution budget remain separate as in `Origin`.

- **Native `reboot`** waits for the server to acknowledge this boot ID before asking the gateway for an immediate restart. The gateway returns the decision from `init`. A running heartbeat with a different boot ID completes the operation. See [the protocol](protocol.md) for the single in-memory attempt after a journal failure and [POCO 203](../boards/poco-c40-recovery.md#boot-203-in-the-reader) for the limits.
- **`exec` of `reboot`** (`reboot on`): the gateway admits it, answers, and 10 s later asks `init`, which checks the policy
  again (750-KRN-0154); meanwhile the session keeps and sends its answer, or sends it after the restart.
  - **With the boot disk gone** (801-KRN-0251): when the file cannot be read now, the policy `init` last read whole and parsed decides the reboot and the gateway's `service` requests, and `init` logs `THE OWNER'S POLICY CANNOT BE READ NOW: THE ONE READ AT <s> S DECIDES`. A file that reads but is absent or unparsable still allows nothing.
- **`exec` of `health`** (no policy line: it reads only the gateway's status), the server's `health_check` (750-EFF-0022):
  - `completed` while the owner's policy is loaded and no boot service is quarantined;
  - otherwise `failed`, exit status 1, naming why.

  Any other command is denied: MIND runs none.
- **`update_agent`** (`update apply`, and the owner's `remote-update`; contract 1.4, 751-EFF-0023): a developer's release
  bundle, downloaded straight into the gateway, which streams it to the updater (`effector.wit` 1.5 `update-begin`,
  `write`, `update-commit`; `update.wit` 1.3 `install-…`):
  - with `remote-update` off (`init`'s `mode`), the gateway refuses it before a byte is downloaded and nothing reaches the
    updater, which asks `init` again itself and checks the bundle as any source;
  - once the release is staged in the other slot, the agent keeps the command in `system/effector/update` and the
    gateway asks the updater to apply it (`update-apply`): the machine restarts at once;
  - after the restart the agent reads the updater's view (`update-state`) and answers `completed` (`updated VERSION,
    slot S confirmed`) once `init` has confirmed the trial boot, or `failed` naming the fall-back.
- **`start_service`, `stop_service`, `restart_service`** (`service NAME ACTION`): the program the server names is the boot
  service; `init` checks the owner's policy again (750-KRN-0121).
- **`performance_measure`** (no policy line: it reads and changes nothing): the Effector agents' fixed benchmarks
  (`effector/src/bench.rs`) run 200 ms at a time between heartbeats, so the agent stays online and busy with it; the
  result is kept in `system/effector/result` and journaled `reported` before its ACK. A task's 16 MiB of memory makes
  the copy move 4 MiB buffers (8 MiB on Linux) and leaves the pointer chase out; the parallel CPU phase needs threads.
  The conditions go with it (the server's `load`): the machine's busy share a second before, over the run, and over
  the run less the agent's own.
- **An action runs once**, for a new command that has not expired and whose answer the journal has room for.
- **Its budget** is the command's `timeout_seconds`, apart from its term in the server's queue; **its answer** is sent
  until the server takes it, even after that term (the server keeps a late one); **meanwhile** the heartbeat says the
  agent is busy with it, and every heartbeat and poll carries the load (contract 1.2, from the server's `ahelp`).

**The agent's mark on the screen** (750-EFF-0015): `effector_gw` calls the compositor's `remote` (`display.wit` 1.2)
each second, so a filled circle beside the link's ring shows who can reach the machine through the agent:
- grey while the session is not connected, not activated, or has not reported for 3 s;
- red when the owner's policy lets it change the machine (a delivery, services, packages, an update past its check, a
  reboot, tests);
- yellow when it may only read.

The session reports its connection each heartbeat (`effector.wit` 1.3 `connection`). The mark goes 3 s after the
gateway stops.

**Telemetry** (750-EFF-0014): every 30 s, a schema 1 sample to `/api/telemetry` (`effector/src/telemetry.rs`), from the
gateway's `sample` (`effector.wit` 1.1) and the session's view of the network cards. Rates (processor load, each
service's processor time) need two samples of the same boot and process, so the first sample has none; a value MIND
does not measure (interface byte counters, swap, disk I/O) is left out, never sent as zero. The first send and each
change in the server's answer give one line.

**Tested** in QEMU (`tests/qemu_smoke.py --suites effector`, x86_64 and
aarch64) against the fixture, the session started by `init` in the development
mode: online with heartbeats at most 1.6 s apart; two commands denied after
journaling; an ACK the server failed retried; the token kept in
`system/effector`; restarted by `svc`, the saved answers read back and a
redelivered command answered from the journal; with the configuration of a
server with another certificate, refused before any request; the token absent
from the log; with a policy collecting `data/reports/`, a 50 000-byte file
uploaded whole with its SHA-256 and answered `completed`, a file outside it
answered `failed: denied` and not sent, both in the gateway's audit; a
1280x800 screenshot sent as a PNG that zlib reads whole, its capture audited;
the system log sent inline; a 68 000-byte delivery written under the policy's
root and one outside it refused; sysmon restarted; telemetry samples that the
fixture's copy of the server's checks accepts, with processor load, 47 services
and the guest's address; restarted, 10 saved answers read back with none
acknowledged again. Host tests:
`tests/effector_{session,json,wire,config,journal,policy,gateway,png,telemetry}_host.rs`. This
is evidence for QEMU against the fixture, not for the real Effector server or a
physical machine (750-EFF-0012).
