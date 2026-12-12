# `msgd`: MIND Core's micro-messenger server (`mmp/1`)

**Version:** 1.0 (2026-12-11) · **Track:** `COM`, communication clients ([TRACKS.md](../../TRACKS.md)) · **Issues:** [950](../../issues/950-our-own-micro-messenger.md), [950-COM-0001](../../issues/950-COM-0001-mmp-protocol-crate.md), [950-COM-0002](../../issues/950-COM-0002-msgd-server.md), [950-COM-0003](../../issues/950-COM-0003-msg-console-client.md) · **Roadmap:** [track G, track D](../../ROADMAP.md) · **Constitution:** [v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) MC-6.6, MC-10.2, MC-10.3, MC-12.3, MC-12.4 · **Russian version:** [msgd_RU.md](msgd_RU.md) (kept in sync; the English text is the reference)

> [!IMPORTANT]
> **Stage 1 transport boundary (MC-12.3):** In Stage 1, connections between `msg` and `msgd` are encrypted on the wire with **TLS 1.3**, **without end-to-end encryption**. The person who operates `msgd` and holds its data directory can read stored messages. End-to-end encryption (X25519 + ChaCha20-Poly1305 for direct conversations, and group encryption for rooms) belongs to Stage 4 of [issue 950](../../issues/950-our-own-micro-messenger.md) and is not claimed here.

## 1. What `msgd` is

`tools/msgd` is a small Linux host server in Rust that speaks the `mmp/1` protocol (`mmp/` crate) over HTTPS (TLS 1.3 via `tools/httpd`'s RustCrypto provider):

- **No foreign account:** accounts exist on one server and are registered only with an invitation token created by the server's operator.
- **Ed25519 identity per account:** the client generates an Ed25519 key pair (stored in `keystore` on MIND Core) and signs a one-time 32-byte server challenge to obtain a bounded-lifetime session token.
- **Direct conversations and small rooms:** UTF-8 text messages up to 4096 bytes between two accounts (`dm:<a>:<b>`) or in rooms of up to 32 members (`#<room>`), ordered strictly by the server's per-conversation sequence number (`seq`), never by client clocks.
- **Crash-safe append-only store:** one framed append-only `.log` and binary `.idx` per conversation plus `meta.log`. An interrupted write loses at most that incomplete final record and never reorders or corrupts earlier messages.
- **Offline delivery and bounded retention:** messages stay until every member of the conversation has acknowledged delivery (`delivered`), then for the configured retention period (`30` days by default), after which they expire.
- **Audit log without message text (MC-10.2, MC-10.3):** `audit.log` records server starts, invitations, registrations, sessions, limits and refusals — never message bodies or bearer tokens.

## 2. Building `msgd`

From a Linux host with the repository's Rust toolchain:

```bash
cargo build --release --manifest-path tools/msgd/Cargo.toml
```

The binary is placed at `tools/msgd/target/release/msgd`.

## 3. TLS certificate and key

Off loopback (`127.0.0.1` / `::1`), `msgd` refuses to start without `--cert` and `--key` and serves **TLS 1.3 only**, using ECDSA P-256 or Ed25519 server keys (`--allow-rsa` exists only for test certificates).

- **With a public CA (e.g. Let's Encrypt):** pass `fullchain.pem` to `--cert` and `privkey.pem` to `--key`. MIND Core clients verify the chain against `tlsroots.pem` on the boot volume.
- **With your own key pinned on clients:** generate an ECDSA P-256 or Ed25519 certificate for your hostname or IP:

  ```bash
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes \
      -keyout msgd.key -out msgd.pem -days 365 \
      -subj "/CN=msg.example.net" \
      -addext "subjectAltName=DNS:msg.example.net" \
      -addext "extendedKeyUsage=serverAuth" \
      -addext "basicConstraints=critical,CA:FALSE"
  chmod 600 msgd.key
  ```

  At startup `msgd` prints its SubjectPublicKeyInfo SHA-256 fingerprint (`MSGD: TLS 1.3, THE KEY'S SPKI SHA-256 <64-hex>`), which a MIND Core client can pin with `msg register ... --pin <64-hex>`.

## 4. Configuration (`msgd.conf`) and limits

Create a data directory (mode `0700`) and, optionally, `<DATA_DIR>/msgd.conf`. All settings have defaults when `msgd.conf` is omitted:

```text
# Per-account rate and volume limits
messages_per_minute 30
bytes_per_day       262144

# Session and challenge lifetimes
sessions_per_account 4
session_lifetime_s   3600
challenge_lifetime_s 60

# Invitations and retention after all members acknowledge delivery
invites_max_active   64
retention_days       30
```

When an account hits a limit, `msgd` refuses the request with HTTP `429` (or `403` for a used/expired invitation) and a JSON `ErrorResponse` naming the exact limit (`rate_limit`, `byte_limit`, `session_limit`, `invite_limit`).

## 5. Running `msgd` and issuing invitations

1. **Create an invitation token** (default: 1 use, valid for 7 days when `--ttl-hours 168` is set):

   ```bash
   mkdir -p -m 700 /var/lib/msgd
   tools/msgd/target/release/msgd invite /var/lib/msgd --uses 1 --ttl-hours 168 > invite-alice.txt
   ```

   Hand `invite-alice.txt` to the user out of band (for example onto the MIND machine's disk or over MIND Link).

2. **Start the server:**

   ```bash
   tools/msgd/target/release/msgd serve /var/lib/msgd \
       --listen 0.0.0.0:8444 \
       --cert /etc/msgd/msgd.pem \
       --key /etc/msgd/msgd.key
   ```

3. **Register and exchange messages from MIND Core:**

   Ensure `netpolicy.txt` grants `msg` a flow to your server's host and port alone (MC-11.6):

   ```text
   msg msg.example.net tcp 8444 3600 1048576
   ```

   Then on the MIND machine's console:

   ```text
   msg register https://msg.example.net:8444 alice --invite-file invite-alice.txt
   msg add bob
   msg send bob "Hello from MIND Core"
   msg read bob
   msg read --follow
   ```

## 6. Renewing the TLS certificate

`msgd` watches `--cert` and `--key` every 10 seconds (`httpd::tls::Reloading`):

- Replace the certificate file atomically (`mv new.pem msgd.pem`). If the renewed certificate keeps the **same private key**, clients that pin its SPKI SHA-256 continue to trust it without reconfiguration, and `msgd` logs `THE CERTIFICATE RELOADED, THE SAME KEY`.
- If you rotate to a **new private key**, `msgd` logs the new SPKI SHA-256 aloud; clients verifying via a CA in `tlsroots.pem` accept it automatically, while clients pinning the old SPKI alone must update their pin.
- If a replacement file is unreadable or mismatched, `msgd` logs the error and continues serving with the previous valid certificate and key.

## 7. Protocol versioning (MC-12.4)

`msgd` serves `/mmp/1/*` alone and requires `"version": "mmp/1"` in every JSON message. Any request to another `/mmp/<version>/*` path or carrying another version field is refused explicitly with `unsupported_version` naming the unsupported version.
