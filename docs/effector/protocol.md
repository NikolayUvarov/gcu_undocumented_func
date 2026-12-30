# MIND Core's Effector agent contract 1.4

**Status:** implementation contract, 2026-10-15; 1.1 and 1.2 on 2026-10-22, 1.3 on 2026-10-29, 1.4 on 2026-10-30; the server's native contract 1.6, its reboot, and single-use LAN operations (direct_v1) on 2026-12-16 (below). No real-machine compatibility is claimed.
**Task:** [750-EFF-0001](../../issues/750-EFF-0001-protocol-contract.md).
Publishing this subset was approved by the maintainer on 2026-10-09
([owner decision](../../issues-human/README.md#7-an-effector-server-for-mind-core)).

## Sources and scope

- ConfigAgent source: `sst-test-deploy` commit
  `a29dd0086bf278e3e913f9b5203a70c96a4abcec`, principally
  `server/agent_protocol.md`, `server/openapi.json`, `server/api.go`,
  `server/commands.go`, `server/operations.go` and `agent/linux/worker.go`.
- The published [native protocol](https://hesere.uz/effector/agent-protocol)
  and [server identity](https://hesere.uz/effector/api/version) were read on
  2026-10-15. The latter reported `1.2.0.214`, build `214`, commit
  `a65552484d69`, build time `2026-10-15T11:25:45Z`.
- The source revision and deployed revision differ. Public documentation GETs
  establish neither authenticated interoperability nor support for MIND's
  operations. [750-EFF-0012](../../issues/750-EFF-0012-run-against-the-effector-server.md)
  records those checks when the agent exists.

**1.1 (2026-10-22):** `token none` in `effector.conf`, for a server that asks no agent token. Nothing else
changed; a configuration without that line behaves as under 1.0.

**1.2 (2026-10-22, the server's runtime rules added 2026-10-23):** the actions the gateway serves, on routes and fields the reviewed server already has
(sst-test-deploy `server/artifacts.go`, `server/file_transfer.go`, `server/telemetry_store.go`, `docs/monitoring.md`).
Everything 1.1 did stays.

- **Every request** carries `X-Effector-Agent-ID: ID`. The server counts the agent's traffic by it; it is not a
  credential.
- **`screenshot` and `collect_logs` answer with an artifact inline**, as the server's other agents send screenshots:
  the result gains `"artifact":{"name","content_type","encoding":"base64","size","sha256","metadata"?,"data"}`, `data`
  last. A screenshot is `image/png`, at most 1280x800 and 2 MiB, with `metadata` `width` and `height`; a log is
  `text/plain; charset=utf-8`, `truncated` when the policy cut it. An artifact above 8 MiB is refused (`failed: bounds`),
  so the ACK stays below the server's 12 MiB. An answer sent after the command's run time (its `timeout_seconds`, or
  the server's default for its kind, from when the agent took it) carries no artifact: it is `completed` with `stdout`
  `not sent: the server had ended the command; NAME SIZE SHA256`. The server keeps nothing of a late answer but its
  status, and the agent is free for the next command at once (750-EFF-0025).
- **`collect_logs`** takes `path` (JSON, or the payload itself): `ring` (the system log) and `boot` (the last boot's
  log) are logs, any other path is a file under the policy's `collect` roots.
- **`deliver_file`** takes `path`, `size`, `sha256` (64 lower-case hex digits), `overwrite` and `max_bytes`; the bytes
  come from `GET /api/commands/file`; the answer is `completed` once the gateway has checked them and named the file.
- **`start_service`, `stop_service`, `restart_service`**: the command's `program_name` is a boot service's name.
- **`exec_v1` with the exact command `update check`** (100005-MOB-0055) needs the owner's `update check`
  or higher permission and a 2.2 updater. Only the origin crosses the gateway with `apply=false`.
  Discovery reads the owner's signed channel metadata and can advance trust counters. It does not process
  recovery orders or change the slot version floor. It returns the running
  version and either no newer release or a verified offer. A missing source, unavailable channel and rejected
  metadata fail separately. The local log names the verified channel. The result confers no permission to
  transfer release files, install, or reboot. No retry as `update_agent` on older builds. A peer cannot set a
  channel, trust root or requested version. Keep POCO on `update check` until local release consent is available.
- **`exec_v1` with the command `reboot`** (the server's `exec`) restarts the machine under the owner's `reboot on`: the
  gateway answers, then asks `init` 10 s later, which checks the policy again (750-KRN-0154); the answer is
  `completed` once the restart is admitted. Every other command is still `denied`: MIND runs none. Once that answer
  is sent, and before an update's apply, the agent sends one heartbeat with `system_state` `shutting_down`. No heartbeat
  or poll follows until the restart, or for 40 s if it does not come (750-EFF-0006).
- **`performance_measure`**: the agents' fixed benchmarks `effector_bogomips_v1` on one thread, `effector_memcpy_v1`
  and `effector_seqio_v1`, run a slice at a time between heartbeats; the result carries the fields the server's
  `AcceptPerformance` checks. The copy moves two 8 MiB buffers and `memory_latency` chases
  `effector_pointer_chase_v1` over exactly 16 MiB, as on Linux, in the session's 48 MiB quota (750-KRN-0158); a phase
  whose memory cannot be had is left out. `cpu_parallel` runs the batch on every CPU at once, on the session's workers (750-KRN-0159) and its own thread, and reports them as `worker_threads`, at most the logical processors; without workers it is left out. `load` gives the
  conditions: a baseline second's busy share, the run's, and the run's less the agent's own, from the gateway's counters.
- **Telemetry**: `POST /api/telemetry`, schema 1, every 30 s, the server's `204` expected. Counters only: processors,
  memory, uptime, the boot services' processes, the volumes, the network cards, and the commands answered (this run
  and in all, kept in `system/effector/executed`).
- **The machine's name (750-EFF-0018, `effector.wit` 1.6).** The heartbeat's `hostname` is the machine's name as `sysmon` answers it (`hostname <name>` in the shell), read again with each telemetry sample. With none set, it is `effector.conf`'s `hostname`, or the machine's own (750-EFF-0017).
- **Time by the server (801-EFF-0027).** The agent keeps the offset of each answer's `Date` from its own clock, and judges a command's term, the ACK's retries and the journal by the server's time. An RTC in local time, or one hours or years off, then runs every command. The heartbeat's `agent_time` stays the device's own.
- **The trial's word (801-EFF-0031).** The agent tells `init` how far it got: `started`, `no-network`, `no-tls`, `refused`, then `accepted` on the first heartbeat the server accepts, which confirms a trial boot (801-KRN-0242).
- **The last heartbeat when `init` stops it (750-EFF-0006).** A worker of the session waits for `init`'s stop notice (`init.wit` 1.12), which `init` takes from any holder of the agent's notice client while the agent runs (750-KRN-0248). On it, the session sends one heartbeat with `system_state` `shutting_down` and ends within the notice's 2 s. A worker `init` refuses tells the session, which logs it; that stop then sends no `shutting_down` heartbeat.
- **Heartbeats during long actions (801-EFF-0039).** A worker of the session sends the session's heartbeat every period while the session is held in a download, a gateway write, an update's staging or the updater's state. Its `busy` names the command in hand, and it carries no `agent_time`.
  - **What the worker holds:** copies of the session's flow, `tls` and `parse` clients, its own TLS session pinned as the session's is, and a page shared with the session. It has no journal, gateway, update or file client.
  - **When it sends:** only while the session says it is in such an action, and only while the session's progress (bytes moved, a gateway call answered) is under 60 s old. A hung session is not shown alive.
  - **When the session stops** (`init`'s notice, or `shutting_down` before a restart it knows of), the worker starts no request after that. If one of its requests is already on the way, the session ends the worker first (a worker descends from the session, so no control privilege is needed). Then it sends its own `shutting_down`, so no heartbeat of the worker's can follow it. The log says `THE HEARTBEAT WORKER'S REQUEST WAS ON THE WAY: THE WORKER ENDED FIRST`.
  - **A worker that ends otherwise** is started again 5 s later. The pause doubles while it keeps ending, up to 10 minutes, and goes back to 5 s after a worker that ran 10 minutes. The log says `THE HEARTBEAT WORKER ENDED (REASON …)` and `STARTS AGAIN IN N S`.
  - **The bound:** a worker that ends during an action leaves the rest of that action without heartbeats, as before this task. The session sees its end once the action is over.
- **A transfer left open by a session that ended (801-EFF-0039).** The gateway keeps one transfer at a time and remembers the PID of the session that opened it. Suppose `init` stops or restarts the agent mid-transfer: a delivery, a file or log going out, a package or a release coming in. When the next session calls, the gateway drops that transfer if the session that opened it no longer runs. It discards the temporary file and audits `transfer of pid N` `abandoned` under the command. The log says `[EFFECTOR_GW] A TRANSFER WHOSE SESSION ENDED WAS DROPPED`. Before this, every later transfer was refused `busy` until the gateway itself restarted.
- **The agent stays reachable (801-EFF-0028).**
  - With no answer from the server for `restart-after` (300 s unless `effector.conf` says otherwise), the agent ends itself, and `init` starts it again. That gives it new clients of `tls` and `parse` and a new connection, so a restarted service does not lose the server. It does not give a new flow grant: `init` keeps the one it took at boot (MC-3.13), so the owner's `netpolicy` line must cover the whole mode ([README](README.md)). It does not end while a measurement runs or the machine restarts on purpose.
  - Meanwhile the gateway's mark stays grey on the screen. The log says each try and why, and `THE SERVER ANSWERS AGAIN, AFTER N S` once it does.
  - A start that fails waits 31 s before it ends, so `init`'s restart budget (3 in 60 s) never quarantines the agent. Only a deliberate switch-off stops it (801, S5).
- **When the journal or the audit cannot be written (801-EFF-0032; MC-6.6, MC-10.6).** This mode is stated here before it is needed.
  - **If `vfs_server` was started again since the agent's start** (its PID in `init`'s list differs), the file clients answer no more. The agent ends, or the gateway for its audit, and `init` starts it with new ones.
  - **With the same `vfs_server`,** storage may be unavailable. Both services and the heartbeats continue:
    - ordinary commands fail with `journal` without running. The restricted `exec_v1 health` gives the failing journal step.
    - a fresh native `reboot` can use an in-memory ACK under the same owner checks as below. The session must be registered and idle, outside a trial or update, with no pending answer. Neither a retained ID nor one being evicted can start recovery. Check expiry again after the ACK. At most one such call to the gateway per agent process, with no durable replay guarantee across a process restart.
    - `exec_v1 reboot` under `reboot on` still acknowledges scheduling only. Check the next boot ID independently. The session refuses a concurrent request or one after the native recovery attempt.
    - the gateway refuses every audited request but that restart, whose audit line is in the system log alone;
    - the answer the journal failed to keep is still sent.
  - **A temporary failure opening the replacement (100005-MOB-0092).** After a runtime rewrite fails at `OpenNew, Io` or `OpenNew, NotFound`, the agent waits one VFS check interval (10 seconds) and retries on the same known VFS PID. The old file must still contain exactly the prior records and ACK states. The agent saves the in-memory result with its current ACK state, verifies both the flushed temporary file and the promoted file, then resumes admission. No action is executed by this retry. Other replacement failures, startup maintenance and trial holds keep their existing rules.
  - **The agent logs** the failure, a change of recovery error and successful verification without any journal contents.
- **The server's rules for reservations and runtime** (its `ahelp`, build 229, 2026-10-23):
  - a command's `expires_at` is its term in the server's queue, not a deadline for its run or its report: once delivered,
    its answer is sent until the server takes it or refuses it for good, and the server keeps a late one
    (`late_acknowledgement`);
  - its own execution budget is its payload's `timeout_seconds` (1–3600), the gateway's deadline for it; without one,
    the server's default for its kind (services 180 s, screenshots 30 s, others 120 s). The heartbeat says
    `renewable_execution_timeout:false` (build 232): a reservation's renewal extends no MIND action, whose commands
    run in the server's fixed mode;
  - while an answer waits for the server, the heartbeat says so (`busy`, `busy_since`, `executing_commands`,
    `occupied_queues` 1, `free_slots` 0), so idle reports never close the command as `agent_execution_unconfirmed`;
  - every heartbeat carries `load` (`load_percent` = 100 x the one-minute load average / cores, `load_average`,
    `cpu_cores`) and every poll `load_percent`, so the server holds operations that ask for a `load_gate`
    (`effector.wit` 1.2 `load`).
- **The journal** adds a line `ID IDENTITY done -` once an answer needs no more ACK, so a restart does not acknowledge it
  again. When full, it drops its oldest record that is acknowledged and past its command's expiry; unacknowledged work
  is still never forgotten, and an action runs only when its answer has room.

**1.3 (2026-10-29, [750-EFF-0021](../../issues-done/750-EFF-0021-a-delivery-answers-with-the-file-read-back.done),
[750-EFF-0022](../../issues/750-EFF-0022-the-servers-health-check.md)):** a completed `deliver_file` says what is on the
machine, and the server's health check is answered. Everything 1.2 did stays.

- **`health_check`.** The server sends it as `exec_v1` of the program's `health_command`; MIND's is `health`. The
  gateway's status answers it, and it needs no policy line, as `status` reads nothing:
  - **healthy** when the owner's policy is loaded and no boot service is quarantined: `completed`, exit status 0;
  - **otherwise** `failed`, exit status 1 and `error` `exit status 1`, as the server's other agents report a health
    command that exits 1;
  - **`stdout`** is one line: `healthy:` or `unhealthy:`, the uptime, the boot services running, and whatever is
    quarantined or missing;
  - **every other command** but `reboot` is still denied.

- **What `stdout` holds:** `delivered PATH SIZE SHA256`, one line:
  - `PATH` is the file's path as the command named it;
  - `SIZE` is its size in bytes, in decimal;
  - `SHA256` is 64 lower-case hex digits.
- **Where the values come from:** the gateway reads the file back under its name once it is published (`effector.wit`
  1.4 `delivered`), so they are the destination's own, not the bytes the agent downloaded.
- **A read-back that differs** from the announced size or SHA-256 is `failed` with `digest`, and the file stays in place.
- **The agent keeps that result until the server takes it,** as it keeps a measurement. Its log line is `ACK ID
  completed WITH ITS RESULT`.
- **If the result cannot be kept,** the answer is the bare `completed` of 1.2: the file was delivered, but its line is
  lost.

**1.4 (2026-10-30, [751-EFF-0023](../../issues/751-EFF-0023-the-agent-installs-a-developers-release.md)):**
`update_agent` installs a developer's release, while the machine's owner has `remote-update` on
([751](../../issues/751-system-updates-at-a-developers-request.md)). Everything 1.3 did stays.

- **The payload:** `size` and `sha256` (64 lower-case hex digits) of the bundle `scripts/release.py bundle` writes, which
  the server serves on `GET /api/commands/file` as for `deliver_file`; `version` (optional: the version it must stage);
  `tries` (1–9, default 1: the trial boot's); `timeout_seconds` (default 1800 here). These names are what MIND asked of
  the server (its inbox, 2026-10-29); its own names, once fixed, replace them.
- **The order:**
  1. the gateway's `update-begin` (`effector.wit` 1.5): the owner's policy must say `update apply`, and `init` must say
     `remote-update` is on, before anything reaches the updater, which asks `init` again itself. A refusal is `failed`
     with `denied`, before a byte is downloaded;
  2. the bundle is downloaded straight into the gateway, which streams it to the updater: nothing of it lands in a file
     the agent or the gateway writes;
  3. the updater checks it as any source (the channel with the release key, the manifest with the boot key, each file,
     the floor) and stages the release in the other slot. A refusal is `failed` with the updater's reason (`digest`,
     `signature`, `older`, `expired`, `malformed`); a `version` other than the one staged is `failed` with `version`,
     and nothing is applied;
  4. the command is kept in `system/effector/update`, flushed, and the release applied: the machine restarts at once.
- **The answer comes after the restart,** from the updater's view, and is journaled and kept until the server takes it:
  - **`completed`**, exit status 0, `stdout` `updated VERSION, slot S confirmed`, once `init` has confirmed the trial
    boot;
  - **`failed`**, exit status 1, when the machine came back in the old slot: `stdout` `fell back: slot S runs version
    V, not W` and the updater's last failure, `error` `fell-back`;
  - **nothing, and nothing kept changes, while `init` says the trial is deciding** (`init.wit` 1.13 `boot`, 801-KRN-0242),
    however long it takes, or that it refused it: the machine then restarts into the slot before, whose agent answers
    `fell-back` from the kept command (801-EFF-0034; 801 S3);
  - **`failed`** with `not-confirmed` if the updater has not confirmed the slot 180 s after `init` did (or, when `init`
    does not say, 180 s after the agent started), `restart` if the restart did not come within 60 s of the apply, `io`
    if the updater's state cannot be read.
- **Meanwhile** the heartbeat says the agent is busy with the command, as for any answer that waits, and no other
  command is taken.

`effector-agent 1.0` is the name of this MIND subset, not a version field that
the existing server negotiates. The server publishes a build identity and an
OpenAPI description, not an `effector-agent` handshake. Before deployment the
owner records the server build reviewed against this contract. Unreviewed
protocol changes require a new contract version and transition; they must not
be silently interpreted as the old contract.

The local fixture [tests/effector_server.py](../../tests/effector_server.py)
implements the wire exchanges below for host and future QEMU tests. It is a
test double with explicit fault injection, not an alternative fleet server.

## Connection, identity and trust

The owner sets one base URL, for example `https://hesere.uz/effector`, with no
trailing slash, a native **AgentToken**, and current/next SHA-256 leaf
certificate pins. Append `/api/...` to the entire base path; dropping
`/effector` talks to the wrong application. URLs supplied by the server must
remain at the configured HTTPS origin and within the configured base path.

Every native agent request carries `Authorization: Bearer <AgentToken>`, unless the owner's configuration says
`token none` (1.1). That is for a server whose `security.mode` is `disabled`, as `hesere.uz` runs on 2026-10-22: it
checks no agent token, so the agent reads no token file and sends no `Authorization` header. A missing token file
never means `token none`; it stops the agent. The pinned TLS connection is the same in both cases. Without the
token, the server cannot tell this agent from anyone who reaches it, but the agent still knows its server by the pin.
Operator `API_KEY` credentials and `/api/v1/operations` belong to the operator
side and are not agent credentials or routes. Never send credentials over
HTTP, follow a redirect, or log a token. Setup must move the token into the
agent's private directory; command arguments and public configuration are not
secret storage.

The server's leaf DER hash must match either configured pin. Check its name,
validity, server purpose and constraints as well as the TLS handshake. The
existing ConfigAgent accepts a pinned leaf as a replacement for an unknown
root, while still validating those properties. MIND's TLS service uses TLS
1.3; an endpoint allowing only TLS 1.2 is incompatible. A rejected pin, name,
certificate time or redirect is an error, not permission to downgrade.

Generate `agent_id` once with at least 64 random bits, store it durably, and
use 1–64 ASCII characters from `[A-Za-z0-9_-]` in this subset. The server
accepts up to 128 bytes; the narrower client grammar makes query construction
unambiguous. Identity is `os_version: "mindcore"`, `arch: "x64"` or `"arm64"`.
Do not advertise Linux or Windows to get their configuration or binaries.

The release version goes in `agent_version`. Device-key fingerprint and image
manifest hash are required run evidence for 750/501, but the reviewed native
heartbeat schema has no fields for them. Do not invent a guarantee that the
server persists unknown fields: agree an extension first and bind the run to
that evidence in the meantime. Likewise `connect-pins` currently cannot send
a device client certificate; token authentication is not device-key identity.

## Routes

JSON is UTF-8 with `Content-Type: application/json`. A request with a body has
an exact `Content-Length`. HTTP/1.1 responses may be length-delimited or
chunked. Only the SSE route intentionally remains open. Unknown object fields
are ignored within the declared bounds; duplicate keys and invalid types are
refused. Missing required fields never acquire permissive defaults.

| Method and suffix | Request | Successful response and interpretation |
| --- | --- | --- |
| GET `/api/config?platform=mindcore-x64` or `mindcore-arm64` | Optional repeated `capability` parameters for implemented features only | `200 {"programs":[]}` or platform-specific definitions. Never consume another OS's program definitions. |
| GET `/api/agent_config?agent_id=ID` | Also `X-Effector-Agent-ID: ID` | `200` runtime settings. The local URL, token and authorization policy cannot be widened by a response. |
| GET `/api/agent_version?platform=PLATFORM` | Also `X-Effector-Agent-ID: ID` | `200` version metadata; unknown or unsupported platform is not an update for MIND. Until signed MIND updates exist, report unsupported and download no replacement executable. |
| POST `/api/heartbeat` | Identity and state below | `200 {"status":"ok"}` registers/refreshes the endpoint. There is no separate registration route. |
| GET `/api/commands/poll?agent_id=ID` | Add `at_capacity=1` while busy | `200 {"commands":[...],"parallel_limit":1}`; activation or update gates may return no commands. |
| GET `/api/commands/stream?agent_id=ID` | `Accept: text/event-stream` | `200`, an SSE wake-up stream; fetch actual commands through poll. |
| POST `/api/commands/ack` | `command_id` and **string** `result` | `200 {"status":"ok"}` accepts the saved result. |
| GET `/api/commands/file?agent_id=ID&command_id=CMD` | A sent `deliver_file` command | `200` bytes, checked against the command's size and SHA-256. |
| POST `/api/commands/file?agent_id=ID&command_id=CMD&sha256=HEX` | A sent `collect_file` command; raw bytes, not JSON | `201` artifact metadata, then ACK the operation. |
| GET `/api/deployment/download/PACKAGE` | A permitted `deploy` command | `200` package bytes. Verify the signed MIND package inside it before installation. |
| POST `/api/deployment/result` | Agent/package/operation, exit code, bounded output, timestamps and `success` | `200 {"status":"ok"}`; report the command result through ACK too. |
| POST `/api/telemetry` | `X-Effector-Agent-ID: ID`, schema 1 samples | `204`, no body; optional after the basic agent works. |

Commands and file transfers require activation when the server enables that
policy. `activation_required:true` means awaiting owner activation, not a
broken connection. Configuration must not automatically enable MIND actions
just because the server supplied them.

## Heartbeat and scheduling

A minimal heartbeat is:

```json
{"agent_id":"mind_test_0123456789abcdef","hostname":"mind-test","os_version":"mindcore","arch":"x64","run_mode":"service","username":"effector","agent_version":"0.1.0","programs":[],"system_state":"running","busy":false,"max_concurrent_commands":1,"occupied_queues":0,"free_slots":1,"config_auto_update_enabled":false,"transport_mode":"https_only","transport":"https"}
```

Send it every 1–2 seconds independently of command execution, SSE and large
transfers. The reviewed server marks an endpoint offline after **5 seconds**
without a heartbeat (`server/agent_registry.go`). Advertising `busy` must not
stop heartbeat. While executing, include `busy_since` (RFC3339),
`executing_commands`, `occupied_queues:1` and `free_slots:0`; on an orderly stop
send `system_state:"shutting_down"`. Invalid RTC time must be diagnosed; it
must not be hidden by disabling certificate-time checks.

Use a separate connection for SSE. Its initial bytes are `: connected\n\n`;
a wake-up is `event: command\ndata: ready\n\n`. The reviewed server closes the
stream within 55 seconds. Reopen after EOF and poll after wake-up and at least
every ten seconds. Network failure reconnects with capped exponential backoff
and jitter; unrelated local work keeps running. A long test must never run on
the loop that sends heartbeats. The first transport slice may use polling
alone, explicitly leaving the SSE acceptance criterion open.

## Commands, results and delivery

The native command has `id`, `agent_id`, `program_name`, `action` and
`new_hostport`. The last field is a historical name: it contains a string,
often itself serialized JSON. State/time fields may also occur. Reject a
mismatched agent ID, malformed payload, expired command, duplicate keys or
unsupported required field before dispatch to the local gateway.

| Action | Payload and intended MIND operation | Until its gateway/policy exists |
| --- | --- | --- |
| `start_service`, `stop_service`, `restart_service` | Configured program maps to an allowlisted service | `denied` |
| `collect_logs` | Path or JSON `path`, `timeout_seconds`; named permitted log source | `denied` |
| `collect_file`, `deliver_file` | JSON path, allowed roots, maximum bytes, deadline; delivery adds artifact ID, size, SHA-256, overwrite | `denied` |
| `exec_v1` | JSON `command`, `run_as`, `session`, `timeout_seconds`; only a test-account msh invocation with declared and permitted grants (501) | `denied` |
| `screenshot` | Empty payload; policy-authorized native capture | `denied` |
| `deploy` | JSON `operation`, `package_id`; only a verified MIND application package | `denied` |
| `update_agent` | JSON `size`, `sha256`, `version`, `tries`: a developer's release bundle handed to the signed system updater while the owner's `remote-update` is on (1.4); never a Windows/Linux ConfigAgent binary | `failed` with `denied` |
| `refresh_config`, `update_agent_config` | Re-read owner-authorized settings; never widen policy or replace origin/token | `denied` until implemented |
| `cancel_command` | The ID of the command to cancel (750-EFF-0052). A `performance_measure` under way ends at its next step: its workers are hurried and collected first (10 s at most), and it answers `cancelled`; the cancel answers `completed`. An update applied and waiting for its restart is not undone: `failed: busy`. Any other command ran within one poll and was answered, or never reached the agent: the plain text `error:command_not_found`, the one plain-text result, because the server reads only that text, and then closes the named command as `cancelled` itself | — |
| `exec`, `powershell_v1`, `console_v1`, `console_users_v1`, `process_stop_v1`, `collect_registration`, `set_hostport`, `uninstall_agent`, unknown actions (what the other agents do and MIND does not: [750-EFF-0051](../../issues/750-EFF-0051-the-agents-functions-beside-the-other-agents.md)) | No permitted mapping in contract 1.0 | `denied` |

An unsupported action must receive a result; silently discarding it leaves the
server waiting. Denial is a typed result, for example this ACK (note the
double JSON encoding):

```json
{"command_id":"cmd-1","result":"{\"status\":\"denied\",\"exit_code\":1,\"stdout\":\"\",\"stderr\":\"\",\"truncated\":false,\"run_as\":\"effector\",\"error\":\"action_not_allowed\"}"}
```

Supported final statuses are `completed`, `failed`, `timeout`, `expired`,
`cancelled`, `rollback`, `run_as_unavailable`,
`interactive_session_unavailable` and `denied`. The reviewed server changes
`completed` with nonzero exit code to `failed`. Do not use ambiguous plain-text
results for this subset, but `cancel_command`'s `error:command_not_found` above. A timeout after dispatch means outcome unknown until
reconciled; it is not evidence that no action occurred.

Journal the command ID, relevant request identity and completed result before
ACK. Retry an unacknowledged result at intervals of at least five seconds,
with backoff, and return the saved result for redelivery; do not re-execute it.
Conflicting reuse of an ID is an error. A permanent ACK rejection retains the
journal entry for diagnosis/reconciliation instead of making it executable
again. Command expiry must not erase evidence of a possibly completed action.

**A redelivery of a command answered before** (750-EFF-0033, the Effector
project's 81-01). The journal keeps every answer, but the files behind two of
them are not kept for ever:
- **A measured result** (`health`, `performance_measure`) stays until the next
  one replaces it. A redelivery of the last is answered with the same result,
  byte for byte, so a server that keeps its first result takes it as a repeat.
- **A collected artifact** (`collect_logs`, `screenshot`) goes once its first
  ACK has ended, since it may be megabytes.
- **An older measured result, or any artifact,** is answered `completed`,
  `exit_code` 0, with `stdout` `answered before: its result went with its
  first answer and is not kept for a repeat` (or `its artifact`). The agent logs
  `EFFECTOR: ACK <id> completed AGAIN, ITS RESULT NOT KEPT: …`. The server keeps
  its first result; the reviewed fixture refuses the different repeat with 409.
- **The action never runs again.** A result lost before its first ACK ended is
  still answered `failed` with `io`, as the loss it is.

### The native reboot (the server's contract 1.6, 750-EFF-0044)

The Effector server's task 114 (`server/agent_protocol.md`, "Перезагрузка и нативный контракт MIND 1.6", sst-test-deploy 173fc8a) adds a typed `reboot` operation. The server sends it only to an agent that says the fields below.

- **Every heartbeat** carries:
  - `native_contract: "1.6"`;
  - `boot_id`, when this boot has one: 1 to 128 letters, digits, `.`, `-` or `_`, the same across the agent's restarts and new at each boot;
  - `reboot_allowed`: the owner's `reboot on`, from the gateway's `reboot-allowed` (`effector.wit` 2.2). It is never true without a `boot_id`;
  - `update_trial_pending`: an update waits for its answer, or this boot's trial is not confirmed yet.
- **The boot ID.**
  - On a Live boot it is `mind-live-` followed by 16 random hex digits, kept in the agent's private directory in `ram:`, so it is gone at the next boot.
  - Elsewhere it is `mind-boot-N`, after `init`'s number of this boot's log (`log:bootN.log`).
  - With neither, none is sent, and the server refuses the operation as unsupported.
- **A poll's `reboot`** (`program_name` and `new_hostport` empty):
  - **Refused:** when the program or payload is set, the boot has no ID, or the policy does not allow it now, the answer is `{"status":"denied","error":"reboot not allowed by the owner"}`.
  - **Admitted:** the agent sends `{"status":"accepted","boot_id":OLD}` after journaling it, with the in-memory exception described above. An ACK of a missing or different result never triggers a restart.
    - Only once that ACK is taken (HTTP 200) is the gateway asked. The gateway checks policy again and audits the request. With zero delay it asks `init` before replying, so a refusal reaches the agent.
    - A refused restart is sent as `{"status":"failed","error":"orderly restart refused: …"}`.
    - No `completed` follows. The server completes the operation when a running heartbeat of the same agent, or of its `expect_agent_id`, names a new boot ID.
- **The older trigger stays:** `exec_v1` with the command `reboot`, under the same `reboot on`.

### Single-use LAN operations (direct_v1, the server's task 115; 750-EFF-0046)

The Effector server's `docs/direct-lan.md` and `build/direct_lan.py`: one admitted operation's bytes go directly between the executor and the agent over a private network, under the server's admission, reservation and audit. It is the same client as the Linux and Windows 11 agents use.

- **The owner's setup.** All three are needed; without them the heartbeat has no `direct` and the regular path stays.
  - `direct A.B.C.D:PORT` in `effector.conf`: a private IPv4 of this machine (10/8, 172.16/12, 192.168/16), and a port of 1024 or more;
  - `direct on` in the policy (`effector.wit` 2.3's `direct-allowed`), with the `deliver` and `collect` roots and `max-bytes` that the files need (at most 1 GiB);
  - `listen effector tcp PORT from EXECUTOR/32` in `netpolicy.txt`.
- **The offer.** The heartbeat carries `direct: {address, port, certificate_sha256}`.
  - It is sent only while the address is an up card's, and is looked at every 10 s.
  - **The certificate** is the device certificate, which `tls`'s server role presents. Its key never leaves the key service.
  - **The pin is stable across restarts,** unlike the Linux agent's. The owner reads it with `tls cert` (the SHA-256 of its DER).
  - **The device key is Ed25519,** so the executor's TLS 1.3 client must offer Ed25519. Python's `ssl` on OpenSSL 1.1.1+ does.
- **A `direct_v1` command** (`operation` `exec`, `collect_file` or `deliver_file`; `new_hostport`; `direct {peer, key_sha256, certificate_sha256}`) runs in this order:
  1. **Checks:** the peer must be on the card's subnet and the pin ours. Then the server's authority is asked: `direct_check: true` on `/api/commands/ack`, answered `direct_active`. On a dropped kept connection it is asked once more on a new one.
  2. **One listener** through `tls` (a client badged `BADGE_TLS_LISTEN`, 750-NET-0124), for the peer alone. A connection from any other address is closed.
  3. **One `POST /direct/{id}`** whose `X-Effector-Local-Key` hashes to `key_sha256`. A wrong one is answered 403, and the listener waits on. After the right one, the listener closes, so a replay finds no one.
  4. **The authority again** at the request, every 3 s while bytes move, and before a delivery is committed.
  5. **The operation:**
     - `exec` runs what the agent runs: `health`;
     - `deliver_file` streams the body into the gateway's delivery;
     - `collect_file` streams the gateway's file back with `Content-Length` and `X-Content-Sha256`, hashing it as it goes.
  6. **The outcome is the command's answer,** sent by the usual ACK. A delivery's or collection's answer is `{"path","status":"completed","exit_code":0,"direct":true,"size","sha256"}`.
- **The refusals** are the Linux agent's codes: `invalid_direct_request`, `direct_not_authorized`, `direct_bind_failed`, `direct_unreachable_or_firewall` (no valid request within 20 s), `direct_cancelled_or_expired` and `direct_source_changed`.

### LAN sessions (direct_session_v1, 750-EFF-0050)

One admission through the server, then any number of local operations for N minutes. MIND proposed the contract through the server's API inbox on 2026-12-19. The server took it as its task 121, live on hesere since 1.2.0.282 (`1cee6127e7d2`), with its client `build/direct_lan.py session open | exec/put/get --session | session close`. Its `docs/direct-lan.md` is the reference.

- **The owner's setup:** direct_v1's three (the `direct` address, `direct on`, the listening line), and `direct-session N` in the policy, the longest session in minutes (1 to 720). The heartbeat's `direct` then says `session: true`.
- **The opening.** A `direct_session_v1` command whose `direct` object holds:
  - `peer`, `certificate_sha256` and `key_sha256` (the SHA-256 of the session's 32-byte key);
  - `minutes`: 180 when not named, cut to the owner's N;
  - `ops`: some of `exec`, `put` and `get`, all three when not named.

  It is refused `direct_not_authorized` without the owner's word, with the peer off the card's subnet, with another pin, or without the server's authority.
- **While it lasts it is the agent's one operation:**
  - the heartbeat worker sends heartbeats naming it `busy`;
  - other commands wait. The executor closes it early by cancelling it on the server;
  - the listener on the owner's address takes the peer alone, a connection per request.
- **A request:** `POST /direct/{session}/{seq}` with:
  - `X-Effector-Local-Key` (the session key, hex);
  - `Content-Length`;
  - `X-Effector-Direct-Op: exec | put | get`;
  - for `exec`, `X-Effector-Command`: `health`, or `panelgrid <line>` under `bench on`;
  - for `get`, `X-Effector-Path`;
  - for `put`, `X-Effector-Path`, `X-Effector-Sha256` and `X-Effector-Overwrite: 0 | 1`, with the body.
- **Request rules:**
  - `seq` is a decimal from 1 and rises strictly: a used one is answered 409;
  - a wrong key is answered 403, and the session goes on;
  - an operation outside the session's `ops` is answered 403;
  - each operation goes through the gateway under the owner's policy as an ordinary one does (roots, `max-bytes`), audited under the session's command. Bodies and answers are direct_v1's.
- **The acceptance.** Once it listens, the agent sends `{"command_id": ID, "status": "accepted", "direct_session": {"expires_at": T}}` on `/api/commands/ack`, with T by the server's clock. The operation stays running.
- **The server's authority** is asked every 30 s and before a delivery is committed.
  - A refusal ends the session at once.
  - Without an answer for 90 s it ends too (`no_server_contact`). A shorter silence does not end it.
  - It also ends when its minutes are over, and on `init`'s stop.
- **Events.** At most every 5 s, `{"command_id": ID, "direct_events": [...]}` goes on `/api/commands/ack`, at most 16 events at a time. Each event names:
  - `seq` and `op`;
  - `command` or `path`;
  - `size` and `sha256` for files;
  - `status`, `exit_code`, `error` and `at`.

  No bytes are sent. Events the server does not take wait for the next report, at most 256 of them.
- **The final answer:** `{"status":"completed","direct":true,"session":{"ended":"expired|revoked|no_server_contact|stopped","minutes":M,"operations":N,"failed":F,"refused":R}}`.
- The log says `LAN SESSION ON …`, each `SESSION <seq> <op> <subject>: <status>`, and `LAN SESSION ENDED (…)`.

### panelgrid's controls (100005-EFF-0049, for 100005-MOB-0078)

- **The operation:** the server's existing `exec_v1`, whose command is `panelgrid` followed by one command line of panelgrid's (100005-APP-0213): `list`, `start --screen NAME`, `show …`, `phase`, `hold`, `next`, `prev`, `play …`, `status` or `stop`, with `--session N` and `--seq N`.
- **What the agent does with it:** it hands the line to the gateway (`effector.wit` 2.4's `bench-put`), only under the owner's `bench on`, and audited.
- **What the program does:** it takes the line through its own client, badged `BADGE_BENCH` (`bench-take`), and answers it (`bench-answer`).
- **The result** is that one-line answer as `stdout`: exit 0 for `OK …`, 1 for `REFUSED: …`.
  - A line nobody answers within 30 s is `expired`.
  - One line waits at a time; another is `busy`.
- **A repeated delivery** gets the saved answer, and the line is not handed again. A line repeated by the server under a new command ID is panelgrid's `--seq` to tell apart.
- **Nothing else crosses:** no shell, no photo, no setting.

## Bounds and errors

| Item | Contract 1.0 client limit or requirement |
| --- | --- |
| HTTP response head | 8192 bytes, using the existing HTTP/parser service limit |
| JSON response body | 16384 bytes; reject overflow before parser IPC |
| JSON structure | 1024 values, depth 16, keys 64 bytes, decoded strings 512 bytes, duplicate keys rejected |
| Work in flight | One command, independently scheduled heartbeat |
| File/package size | Owner-policy bound checked before allocation or download; never more than server's 1 GiB |
| Journal | Bounded and durable; when full, refuse new dispatch rather than forgetting unacknowledged work |
| Output | Bounded, with explicit `truncated`; never include credentials or private journals |

The current JSON limits are a real integration limitation: `exec_v1` embeds
its JSON in one string, while the server can accept commands up to 32768
bytes. The initial agent must refuse a payload beyond 512 decoded bytes;
larger test scripts need a versioned parser extension or a delivery/reference
protocol. The server's 12 MiB ACK ceiling is not a reason to allocate that much
in MIND. The local fixture deliberately caps all JSON bodies at 64 KiB and
binary fixtures at 1 MiB per file; those are test-fixture limits, not claims
about the production server.

Expected errors are JSON objects with `error` and sometimes `code`. Retry
network failures, 429 and 5xx with backoff; do not follow 3xx. 400/401/403/404/
405/409 require diagnosis or changed configuration. In particular distinguish
bad token (401), denied scope/activation (403 or gated poll), unknown route/
platform (404), malformed payload (400) and state conflict (409). Close or
drain a response before reusing its connection.

## Compatibility work still needed

At the reviewed source revision, `programsForPlatform` falls back to the
Windows list for `mindcore`, file transfer chooses Windows paths for every
non-Linux platform, and native version/download routing has no MIND platform.
Add explicit MIND configuration and path/capability rules in the ConfigAgent
project; do not work around them by lying about the OS. The historical
external task 75 now concerns console credentials; the current MIND-specific
records are the task paths below.

The 2026-10-15 audit prepared external task
`issues-done/81-mindcore-server-platform-boundary.task.md.done` on an isolated ConfigAgent
`ASTRA` branch from `a29dd0086bf278e3e913f9b5203a70c96a4abcec`: separate MIND
programs, explicit MIND path roots and refusal of generic binary metadata.
Its server tests pass locally; the change has not been deployed. Active
external follow-up `issues/81-mindcore-01-agent-and-live-acceptance.task.md`
records release and real-agent checks. The separate open requirement
`issues/81-mindcore-02-package-metadata.task.md` covers exact package
size/hash binding and MIND architecture/non-shell entries with
[750-EFF-0008](../../issues/750-EFF-0008-application-packages.md); neither
task 81 nor 81-01 establishes signed-package support. These prepared changes
do not change the observed live-server compatibility statement above.

The next MIND slice is a persistent token-authenticated session, not a port of
the Linux Go binary: that binary requires Linux processes, files and systemd.
Use `libmind::http::Connection`, `tls.connect-pins` and `parse.json`; keep the
local operations in the separately authorized gateway. Existing tasks
[0003](../../issues-done/750-EFF-0003-interface-and-policy.done),
[0006](../../issues/750-EFF-0006-session-service.md),
[0007](../../issues/750-EFF-0007-gateway-service.md) and
[501](../../issues/501-effector.md) retain their remaining acceptance criteria.
