# The proxy: unRedirector on MIND Core

**Version:** 0.3 (2026-12-17): a boot service that `init` starts (104000-KRN-0359), its file read through `init`'s scope (104000-PRX-0005). 0.2 (2026-12-12): the reverse proxy over plain HTTP, its pools and their passive health, https upstreams (104000-PRX-0002); the configuration read again when it changes (0004). 0.1: the forward proxy (0001).

`unred` is `unRedirector-rust` (`unred-rs`) ported to MIND Core ([104000](../../issues/104000-unredirector-on-mind-core-and-the-proxy-only-mode.md)). This page says what is ported and how it behaves: the forward proxy, which the proxy-only mode needs, and the reverse proxy over plain HTTP. That mode, in which no program but the Effector agent reaches the internet except through the proxy, is not built yet: it needs `NET`'s policy line, loopback in `netstack`, and the clients going through the proxy (`issues/requests-NET.md`).

## Where it runs

- **A boot service** (104000-KRN-0359, on `main` since `6fea3f119`, 2026-12-17). `init` starts it once all three hold:
  - its image is on the boot volume (handoff 52, last before the shell);
  - `data/unred/config.json` exists;
  - a policy line names it: a line for program `unred`, or a `proxy-only` line, which names its proxy.

  Until then `init` says why once (`[INIT] unred NOT STARTED: …`) and looks again. Once started, it restarts as any boot service does.
- **The policy's lines** for program `unred` decide what it may reach and where it may listen:
  - `unred A.B.C.D tcp PORT`, or a `browse unred public tcp …` line, for the hosts it reaches;
  - `unred dns`, for names;
  - `listen unred tcp 3128 from A.B.C.D/BITS`, for the clients that may connect.
- **What it holds:** its flow, a read-only scope of `data/unred/` (the file is opened through it, 104000-PRX-0005), and `tls`'s client for the HTTPS front end. It holds no keys, no devices, no other files and no right to grant anything.
- **Not from the shell any more:** a boot image is not a program the shell runs, so `run unred &` and `unred --check-config` find nothing there (found in 104000-KRN-0359).

## Its configuration

- **The file:** `data/unred/config.json`, in `unred-rs`'s format: one JSON object, at most 64 KiB, within `mind::json`'s bounds.
- **Notes:** keys starting `comment` or ending `-OFF` are ignored, as in `unred-rs`.
- **Refusals:**
  - any other key the port does not take refuses the whole file, by name. So no setting is silently lost;
  - `unred-rs`'s own keys that are not ported yet say `not ported to MIND Core yet`.
- **The verdict is in the service's log** (`dmesg -s unred`):
  - at start, what it took (`[UNRED] FORWARD PROXY: …`, `[UNRED] REVERSE PROXY: …`) and its listeners;
  - a file refused at start: the reason, by key, and the service ends;
  - a file changed later and refused: the reason, and `THE LAST GOOD ONE STAYS`.

```json
{
  "comment": "the bench's proxy",
  "forwardProxy": {
    "listen": ":3128",
    "allow": ["*.example.com:443", "updates.example.org", "10.0.0.5:80"],
    "deny": ["bad.example.com"],
    "connections": 3,
    "idleSeconds": 300
  }
}
```

### `forwardProxy`

| Key | Meaning |
|---|---|
| `listen` | `":PORT"`, `"PORT"` or `"A.B.C.D:PORT"`: the TCP port it listens on. Who may connect is the listening grant's. |
| `allow` | Patterns of hosts the clients may reach, at most 256. Without one, nothing is allowed. |
| `deny` | Patterns that are refused even when an allow pattern names them, at most 256. |
| `connections` | Client connections at once, 1 to 3 (default 3). Each takes two of the 8 sockets `netstack` gives a client, beside the listener. |
| `idleSeconds` | A connection with no byte either way for this long is closed, 1 to 86400 (default 300). |

**A pattern** is `host[:port]`; without a port it names any port.
- `host` is one of:
  - `*`, any host;
  - `*.suffix`, any name below the suffix, but not the suffix itself;
  - a name, matched without regard to case;
  - a dotted IPv4 address.
- A deny pattern wins over an allow pattern.
- **A name that resolves to an address that is not public** (this network, the private ranges, loopback, link-local: `mind::network::public`) is not followed unless an allow pattern names that address itself. So a name cannot lead inside.

### The reverse proxy: `listen-proxy-http`, `rules`, `rulesURL`, `balancer-weight`, `balancerHealth`

These keys are read as `unred-rs` reads them (its README and `docs/balancer.md`).

- **`listen-proxy-http`:** `":PORT"` or a list of up to 2. These are the plain HTTP ports of the reverse proxy.
- **`rules`:** a route key and its target, at most 256.
  - **Keys:** `host/path`, `:PORT/path` or `host:PORT/path` (with `http://` or `https://` the port is required), or `""`, the last resort.
  - **The order of matching:** exact `rulesURL` paths first, then rules with the local port (the host's, then the port's own), then the longest literal `host` + `path` prefix.
  - **Targets:** `http(s)://HOST[:PORT][/path]`. A leading `!` strips the matched prefix; the encoded path and the query are kept.
- **`balancer-weight`:** a target named here is a pool, flat (`{"http://a": 3, "http://b": 1}`) or in tiers (`{"primary": {…}, "backup": {…}}`).
  - The choice is a deterministic weighted round robin over the healthy primary members, then the healthy backup, then all of them, so a pool fully down still gets a try.
  - A weight of 0 turns a member off. A negative weight, an overflowing total, or a member in both tiers is refused.
- **`balancerHealth.passive`:** `maxFails` (0 is 3) attempts in a row with no response head put a member down for `failTimeoutMs` (0 is 30000).
  - A response of any status, 5xx too, clears the count.
  - `recoveryProbe: true` is refused, as in `unred-rs`.
- **`balancerHealth.active`** with `enabled: true`: every `intervalMs` (0 is 5000), `GET` of each pool member's base plus `path` (empty is `/health`; absolute, no query).
  - **Healthy:** its status is one of `expectStatus` (none: 200 and 204), and a non-empty `expectBody` (at most 4096 bytes) is found in the body's first `len + 256` bytes.
  - **Deadline:** the whole probe must finish within `timeoutMs` (0 is 2000).
  - **No redirect is followed.** An https member's certificate is checked against the roots.
  - **Independent of the passive verdict:**
    - a failed probe keeps the member out, even without `passive`;
    - only a passed probe lets it back;
    - a passed probe also clears the passive count, as `unred-rs`'s `note_probe` does.
  - **One probe at a time.** `unred-rs` runs one per member, but here one socket of the 8 is kept for the probes while they are on, so the forward proxy's connections are one fewer at most. A round over N members takes at most N × `timeoutMs`.
  - **The log** says `http://… DOWN: THE PROBE …` and `UP: THE PROBE PASSED` when a member's verdict changes.
  - A configuration read again keeps the records of the members it keeps, and forgets the others (`unred-rs`).
- **The request:** in origin form, with one `Host` (none only for HTTP/1.0).
  - It goes on with the route's path and query, the upstream's own `Host`, and `X-Forwarded-For`, `-Host` and `-Proto` as `unred-rs`'s configuration mode sets them. The client's own are not passed on.
  - Hop-by-hop headers are dropped, and `Connection: close` is set.
  - A request no rule names is answered 404.
- **An `https` upstream** is reached through the `tls` service on the proxy's own flow. Its certificate is checked against the roots for its name, as `unred-rs` checks its backends.
- **`host-retry`:** absent or 0 is 3, -1 is none, or 1..=100, as in `unred-rs`.
  - **What is sent again:** a request with no body (no `Transfer-Encoding`, no `Content-Length` but 0), when its upstream could not be reached: its name did not resolve, or its TCP connect failed or timed out, before the upstream took a byte.
  - **How:** the route is chosen again with the members' health at that moment. The same target is tried again only after 1 s.
  - **Never:** a TLS failure, or an upstream that answered.
  - The log says `SENT AGAIN (N LEFT)`.
- **Not ported yet:** `file://` targets, `regExpRules`, `configs` (104000-PRX-0003).

### The TLS frontend: `listen-https`, `listen-http`; `certs` refused

- **`listen-https`:** `":PORT"` or a list of up to 2. The reverse proxy's routes are served behind TLS 1.3 through the `tls` service's server role (`tls.wit` 1.3).
  - **What a client gets:** the device certificate, or `tlsserver.pem`'s chain whose first certificate holds the device key, as `httpd` serves.
  - **The key:** every signature is made by the key service, so the private key never enters `unred` or `tls`.
  - **The request upstream** carries `X-Forwarded-Proto: https`.
  - **One protocol only:** HTTP/1.1. `unred-rs` offers HTTP/2 as well through ALPN.
- **`listen-http`:** `":PORT"` or a list of up to 2. It answers every request with `301` to `https://HOST[:PORT]/path?query`: the same host, on the first `listen-https` port, with 443 left out. This is `unred-rs`'s redirect. Without `listen-https`, the file is refused.
- **`certs` is refused by name.** In `unred-rs` it names certificate and key files by SNI. On MIND Core a private key never sits in a file a program reads (MC-11), so the frontend presents the device's own certificate, as above, and no other.
- **Who may listen.**
  - A program run from the shell holds a TLS client badged `BADGE_TLS_NO_DEVICE`, which may not present the device. Its `listen-https` is refused: the log says so once, and the other listeners serve.
  - The frontend serves only when `init` starts `unred` as a boot service with a TLS client of its own (104000-KRN-0359).
  - The port also needs a listening grant: `listen unred tcp PORT from NET/BITS`.
- **The 8 sockets.** Every listener of every kind takes one of the 8 sockets a client has, each connection takes two, and the active probes one. A file whose listeners leave no socket for a connection is refused.

### Changing the configuration

`unred-rs` reads its configuration again on SIGHUP. MIND has no signals, so `unred` looks at the file every 2 s.
- **A changed file that parses** takes effect for the next connections: the forward rules, the routes, the pools' health and the limits.
- **A file that is refused** leaves the last good one in force, and the log says so once.
- **Changed listeners** take effect at the next start, and the log says so.

## What it does with a client

- **The request head:** one per connection, at most 8 KiB and 64 header lines, in printable ASCII. It must be whole within 10 s.
- **`CONNECT host:port`:** a tunnel. Once the host's connection is set up, the client gets `HTTP/1.1 200 Connection established`, and the bytes are carried both ways unread. TLS stays end to end.
- **A plain request in absolute form** (`GET http://host[:port]/path`) is sent on to the host with its head rewritten:
  - the origin form, and its own `Host`;
  - no hop-by-hop or proxy headers: `Connection` and the headers it names, `Proxy-Connection`, `Keep-Alive`, `TE`, `Trailer`, `Upgrade`, `Proxy-Authorization`, `Proxy-Authenticate`;
  - `Connection: close`;
  - the body and the answer are carried as they come.
- **Refused, with their status:**

  | Status | What |
  |---|---|
  | `403` | a host the rules deny or do not allow, or a name that resolves inside |
  | `400` | an `https://` URL without `CONNECT`; an origin-form request; a host that is not a name or an IPv4 address; userinfo; `Content-Length` twice with different values, or beside `Transfer-Encoding` |
  | `408` | no whole head in time |
  | `431` | a head too large |
  | `502` | a name that does not resolve, or a host that refuses |
  | `504` | a host that does not answer within 10 s |
  | `505` | not HTTP/1.1 or HTTP/1.0 |

- **The log:** each connection's end is one line, with the client, the host and the address it resolved to, the status, the bytes each way and the time:
  `[UNRED] TUNNEL 10.0.2.2:51234 -> example.com:443 (93.184.216.34): 200 done, UP 517 DOWN 4210 BYTES, 812 MS`.

## Tested

- **On the host:** `tests/unred_host.rs`, covering the patterns, private addresses, both request forms, the rewrite, the refusals and the configuration's keys.
- **In QEMU:** the `net` suite's `proxy_check`, also alone as `--suites proxy`.
  - **The setup:** the host is the client through a forwarded port, and an HTTP server on the host (QEMU's 10.0.2.2) is the target.
  - **What it shows:**
    - a plain request sent on with its own `Host` and `Connection: close`, with no proxy header;
    - a `CONNECT` tunnel carrying a request;
    - a port the rules do not allow refused with 403, and an `https` URL without `CONNECT` with 400;
    - each of them logged.
  - **x86_64 and aarch64:** passed (2026-12-12).
- **Not on a machine** (MC-12.1).

## Not done

- **The proxy-only mode itself**, and loopback, so programs on the machine are its clients (`NET`).
- **Who the client is:** over loopback the proxy would see only an address. Rules per program wait for the stack to name one.
- **The rest of `unred-rs`** (104000-PRX-0003): `file://` targets, `regExpRules`, `configs`, authorisation, limits, the traffic budget, the operator endpoints, WebSocket, the cache, HTTP/2 and HTTP/3.
- **More than 3 connections at once:** that waits for more sockets a client (264-NET-0118).
- **A name is resolved with the loop waiting** (up to 3 s), as `socket.wit`'s `resolve` answers only when done.
