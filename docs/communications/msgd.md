# `msgd`: MIND Core's micro-messenger server (`mmp/2`)

**Version:** 2.0 (2026-12-12) · **Track:** `COM`, communication clients ([TRACKS.md](../../TRACKS.md)) · **Issues:** [950](../../issues/950-our-own-micro-messenger.md), [950-COM-0001](../../issues-done/950-COM-0001-mmp-protocol-crate.done), [950-COM-0002](../../issues-done/950-COM-0002-msgd-server.done), [950-COM-0003](../../issues/950-COM-0003-msg-console-client.md), [950-COM-0009](../../issues/950-COM-0009-msg-fullscreen-tui.md), [950-COM-0014](../../issues-done/950-COM-0014-mmp2-e2ee-and-checkpoint-inbox.done) · **Roadmap:** [track G, track D](../../ROADMAP.md) · **Constitution:** [v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) MC-6.6, MC-6.11, MC-6.12, MC-10.2, MC-10.3, MC-12.3, MC-12.4 · **Russian version:** [msgd_RU.md](msgd_RU.md) (kept in sync; the English text is the reference)

> [!IMPORTANT]
> **`mmp/2` End-to-End Encryption & Metadata Boundary (MC-12.3):** Connections between `msg` and `msgd` run over **TLS 1.3**, and message payloads are end-to-end encrypted (`X25519` + `HKDF-SHA256` + `ChaCha20-Poly1305`). `msgd` validates envelope bounds, sender authentication, idempotency, and sequence numbers while storing **only opaque ciphertext envelopes** that the server operator cannot decrypt. Because `msgd` routes messages and publishes account key bundles (`GET /mmp/2/keys`), the server operator still observes routing metadata (sender, recipient/room, timestamps, ciphertext size), and users should verify peer keys out-of-band via 60-digit safety numbers (`msg safety <peer>` / `msg verify <peer> <number>`).

## 1. What `msgd` is

`tools/msgd` is a small Linux host server in Rust that speaks the `mmp/2` protocol (`mmp/` crate) over HTTPS (TLS 1.3 via `tools/httpd`'s RustCrypto provider):

- **No foreign account:** accounts exist on one server and are registered only with an invitation token created by the server's operator.
- **Signed Ed25519 + X25519 key bundle per account:** on registration, `msg` generates an `Ed25519` identity key pair and an `X25519` encryption prekey signed under `Ed25519` (64 secret bytes sealed in `keystore` on MIND Core, `000-NET-0045`). Sessions open by signing a one-time 32-byte server challenge with `Ed25519`.
- **Direct E2EE and up-to-32-member room E2EE:**
  - Direct messages (`dm:<a>:<b>`) use ephemeral + static `X25519` + `HKDF-SHA256` + `ChaCha20-Poly1305` AEAD binding `"mmp/2"`, sender, recipient, and `client_id` in AAD, with UTF-8 plaintext bounded to `<= 4096` bytes.
  - Symmetric 60-digit safety numbers (`12` groups of `5` digits) are computed symmetrically over both peers' canonical `(account, ed25519_pk, x25519_pk)` bundles, checked via `msg safety <peer>` and `msg verify <peer> <number>`, and shown in the full-screen `mind::tui` top bar (`TLS 1.3 | E2EE`, `TLS 1.3 | E2EE verified`, or `TLS 1.3 | E2EE KEY CHANGED!`).
  - Rooms (`#<room>`, up to 32 members) use per-sender symmetric `ChaCha20-Poly1305` keys wrapped individually to each member's signed `X25519` key (`room-key` envelope) and automatically rotated whenever room membership changes (`msg rooms create` / `msg rooms update`).
- **Crash-safe append-only opaque store:** one framed append-only `.log` (`MMP2`) and binary `.idx` (`IDX2`) per conversation plus `meta.log`. An interrupted write loses at most that incomplete final record and never reorders or corrupts earlier messages.
- **`mind::checkpoint` format 4 client persistence (`issues/313`, MC-6.11, MC-6.12):** on MIND Core, `msg` checkpoints each account's `inbox` (`last_event_id`) and verified peer-key SHA-256 digest in `SLOT_BLOCKSTORE` under `checkpoint/msg.<account>` (`CONTRACT = "msg"`, `VERSION = 1`, `SCHEMA = 1`, format 4 `Need` rebinding and concurrent epoch fencing), falling back to `SLOT_OWN` when `SLOT_BLOCKSTORE` is absent.
- **Offline delivery, idempotency (MC-6.6), and bounded retention:** duplicate `(sender, client_id)` sends are stored once; messages stay until every member acknowledges `delivered`, then for the configured retention period (`30` days default).
- **Audit log without message text (MC-10.2, MC-10.3):** `audit.log` records server starts, invitations, registrations, sessions, limits, and refusals — never plaintext or bearer tokens.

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

## 5. Running `msgd`, verifying safety numbers, and exchanging E2EE messages

1. **Create an invitation token:**

   ```bash
   mkdir -p -m 700 /var/lib/msgd
   tools/msgd/target/release/msgd invite /var/lib/msgd --uses 1 --ttl-hours 168 > invite-alice.txt
   ```

2. **Start the server:**

   ```bash
   tools/msgd/target/release/msgd serve /var/lib/msgd \
       --listen 0.0.0.0:8444 \
       --cert /etc/msgd/msgd.pem \
       --key /etc/msgd/msgd.key
   ```

3. **Register, verify safety numbers, and exchange E2EE messages on MIND Core:**

   Ensure `netpolicy.txt` grants `msg` a flow to your server's host and port alone (MC-11.6):

   ```text
   msg msg.example.net tcp 8444 3600 1048576
   ```

   Then on the MIND machine's console (or run `msg` with no arguments inside `wm` for full-screen TUI mode):

   ```text
   msg register https://msg.example.net:8444 alice --invite-file invite-alice.txt
   msg safety bob
   msg verify bob "<60-digit safety number>"
   msg send bob "Hello from MIND Core"
   msg rooms create core bob charlie
   msg rooms update core bob
   msg checkpoint
   ```

## 6. Renewing the TLS certificate

`msgd` watches `--cert` and `--key` every 10 seconds (`httpd::tls::Reloading`):

- Replace the certificate file atomically (`mv new.pem msgd.pem`). If the renewed certificate keeps the **same private key**, clients that pin its SPKI SHA-256 continue to trust it without reconfiguration, and `msgd` logs `THE CERTIFICATE RELOADED, THE SAME KEY`.
- If you rotate to a **new private key**, `msgd` logs the new SPKI SHA-256 aloud; clients verifying via a CA in `tlsroots.pem` accept it automatically, while clients pinning the old SPKI alone must update their pin.
- If a replacement file is unreadable or mismatched, `msgd` logs the error and continues serving with the previous valid certificate and key.

## 7. Explicit `mmp/2` transition and version refusal (MC-12.4)

`msgd` serves `/mmp/2/*` alone, requires `"version": "mmp/2"` in every JSON message, and uses `MMP2`/`IDX2` store headers. Superseded `/mmp/1/*` requests, `"version": "mmp/1"` payloads, and `MMP1` store files are refused explicitly by name (`"mmp/1 is superseded by mmp/2 (MC-12.4)"`) rather than silently translated (`AGENTS.md` §3; `MC-12.4`).
