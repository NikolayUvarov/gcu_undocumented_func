# Target-initiated builds without a native compiler: `mbuild` and `tools/mbuildd`

**Version:** 1.1 (2026-12-28): `tools/mbuildd` writes `store <n>` from `blockstore/src/store.rs` into signed manifests ([310-DEV-0019](../../issues-done/310-DEV-0019-mbuildd-store-layout.done)); 1.0 (2026-12-13) · **Track:** `DEV` ([TRACKS.md](../../TRACKS.md)), main task [650](../../issues/650-building-on-the-target.md) (stage 2, [650-DEV-0014](../../issues-done/650-DEV-0014-remote-target-build-and-trial-update.done)) · **Russian:** [mbuild_RU.md](mbuild_RU.md)

Stage 2 of [650](../../issues/650-building-on-the-target.md) enables source edits made directly on a MIND Core machine (fetched via `mgit` and edited on the target) to be compiled with the pinned host toolchain, signed (`350`), and activated **solely through MIND Core's self-update trial boot with last-known-good (`351`)**, with no manual step on the host.

It consists of two pure-Rust components:

1. **`mbuild` (`mbuild/`):** `#![no_std]` on-target console program on MIND Core (`x86_64` and `aarch64`) that inspects an `mgit` working tree (`status`, `diff`) and submits `base_commit` plus validated working-tree changes to a pinned `mbuildd` host over TLS 1.3.
2. **`tools/mbuildd` (`tools/mbuildd/`):** authenticated TLS 1.3 Linux host build and release server that checks out `base_commit` in an isolated scratch workspace, verifies `rust-toolchain.toml` is pinned (`MC-9.1`), applies the bounded patch, runs the build, reads `pub const LAYOUT: u16` from `blockstore/src/store.rs` in the built tree (failing the build if missing, `310-DEV-0019`), signs the resulting `MIND-MANIFEST 1` (`version <n>` followed by `store <n>`, `350`) and `351` channel/timestamp metadata, and serves the standard `351` HTTPS update tree directly to MIND Core's unmodified `updater` service.

---

## Trust, capability boundaries, and key roles (`MC-3.1`, `MC-9.1..9.6`, `MC-12.3`)

- **`mbuild` never writes boot partitions or system slots.** On MIND Core, only `updater` holds `BADGE_UPDATE` ([351-UPD-0008](../../issues-done/351-UPD-0008-update-zone-in-vfs.done)). `mbuild` holds no update-zone VFS right and no `SLOT_UPDATE` capability; it requests only:
  `REQUEST_CONSOLE | REQUEST_FILES | REQUEST_NETWORK | REQUEST_TLS | REQUEST_PARSE | REQUEST_SECRETS | REQUEST_OWN | REQUEST_UPDATE_READ`.
- **Directory-confined VFS before network traffic (`MC-3.1`, `MC-3.4`).** Before opening any network socket or reading repository metadata, `mbuild` confines its VFS authority to a read-only `Dir::scope` over the target `<worktree>` directory and drops `SLOT_FILE`, `SLOT_VFS`, and `SLOT_STOREFS`.
- **Pinned TLS 1.3 only (`MC-11.6`).** `mbuild` connects exclusively via `tls::connect_pinned` (using the launcher's `BADGE_TLS_NO_DEVICE` client) verified against the 64-hex SHA-256 of the server's SubjectPublicKeyInfo (SPKI). Plain `http://` URLs and unpinned servers are refused with an explicit `(MC-11.6)` diagnostic.
- **Parser isolation (`MC-11.11`).** All HTTP response headers and JSON payloads from `mbuildd` are parsed through `SLOT_PARSE` (`mind::parse::Service` and `mind::idl::parse::json`), never by an in-process HTTP/JSON parser inside `mbuild`.
- **Authenticated requests without secret disclosure (`MC-10.3`).** Every `/mbuild/1/...` request carries `Mbuild-Auth: hmac-sha256 <64-hex>` computed over `"mbuild/1\n<METHOD>\n<PATH>\n<body_sha256>\n"` using a 32-byte key sealed in `keystore` (`SLOT_SECRETS`, `mbuild-token`) or read from `--token-file`. Neither `mbuild` nor `mbuildd` ever echoes or logs secret tokens or expected MACs.
- **Explicit protocol versioning (`MC-12.4`).** Both `mbuild` and `tools/mbuildd` speak `mbuild/1` alone. Requests to `/mbuild/0/...`, `/mbuild/2/...`, or payloads naming any protocol other than `"mbuild/1"` are refused by name citing `MC-12.4`.
- **Key roles and provenance (`351-UPD-0009`, `MC-9.4`, `MC-9.6`, `MC-12.3`).** Transport TLS and HMAC authentication authorize *build execution* on `mbuildd`; they never make an image trusted on MIND Core. `updater` and the UEFI bootloader still verify `keys/current` against the built-in root threshold, `timestamps/<channel>` with the timestamp role, `channels/<channel>` with the release role, `MANIFEST.SIG` with the boot role, and every staged file by size and SHA-256 ([keys.md](../update/keys.md)).
  - Separation between official production release keys and developer trial-build keys follows [351-UPD-0009](../../issues/351-UPD-0009-rollback-policy-and-key-roles.md).
  - `--test-keys` on `mbuildd` uses the public test seeds of `scripts/sign_manifest.py` and `scripts/release.py` for local development and QEMU acceptance runs only, and logs an explicit warning at startup; it is never used for an official release (`MC-12.3`).

---

## Running `tools/mbuildd` on the build host

```bash
cd tools/mbuildd && cargo build --release
target/release/mbuildd serve /var/lib/mbuildd \
    --repo /srv/mind-core.git \
    --releases /var/lib/mbuildd/releases \
    --token-file /etc/mbuildd/token.hex \
    --listen 0.0.0.0:8455 \
    --cert /etc/mbuildd/chain.pem \
    --key /etc/mbuildd/key.pem \
    --boot-key /etc/mbuildd/boot.seed \
    --release-key /etc/mbuildd/release.seed \
    --timestamp-key /etc/mbuildd/timestamp.seed \
    --keys-file /etc/mbuildd/KEYS
```

At startup `mbuildd` prints the server certificate's SPKI SHA-256 pin (`MBUILDD: TLS 1.3, SPKI SHA-256 <64-hex>`), which goes into both `mbuild setup --pin <64-hex>` and `update.txt` on the target device.

### Endpoints and limits

| Route | Method | Auth | Purpose and bounds |
|---|---|---|---|
| `/mbuild/1/submit` | `POST` | `Mbuild-Auth` | Enqueues a build of `base_commit` (40-hex SHA-1) + `changes` (`add`, `modify`, `delete`) for `arch` (`x86_64` or `aarch64`). Max 256 files, max 1 MiB cumulative patch bytes, relative paths only (rejects `..`, `/`, `\`, `:`, `.git`, `.mgit`, symlinks, and control characters, `MC-11.5`). Returns `202 Accepted` with `job_id`. |
| `/mbuild/1/jobs/<id>` | `GET` | `Mbuild-Auth` | Returns job state (`queued`, `building`, `ready`, `failed`), pinned `toolchain`, `channel`, signed `release_version`, `manifest_sha256`, and sanitized `log_summary` (`<= 2048` B). |
| `/mbuild/<other>/...` | any | — | Refused with `400 Bad Request` (`unsupported_version`) naming the rejected version and `mbuild/1` (`MC-12.4`). |
| `/keys/...`, `/channels/...`, `/timestamps/...`, `/releases/...`, `/blobs/...` (and `/updates/...`) | `GET`, `HEAD` | public `351` layout | Standard [scripts/release.py](../../scripts/release.py) layout with `Range: bytes=...` (`206 Partial Content`) served via `tools/httpd`'s layout & range validators so MIND Core's `updater` fetches and resumes directly. |

---

## Using `mbuild` on MIND Core

### 1. Inspect and edit an `mgit` checkout on the target

```text
MIND> mgit clone --depth 1 https://git.example/mind.git data/src
MIND> edit data/src/uptime/src/main.rs
MIND> mbuild status data/src
MIND> mbuild diff data/src
```

- `mbuild status <worktree>` reads `.mgit/HEAD`, `.mgit/index`, and `.mgit/objects/` (supporting `mgit` loose objects, zlib-compressed Git loose objects, and Packfile v2 `.pack` archives with `OFS_DELTA`/`REF_DELTA`), reporting every `A` (added), `M` (modified), and `D` (deleted) file with its Git blob SHA-1 and SHA-256 digests.
- `mbuild diff <worktree>` prints a unified diff (`--- a/...`, `+++ b/...`, `@@ ... @@`) computed locally on the target.
- Invoking `mbuild` with no arguments (including from `wm`'s `Other > mbuild` menu) prints the running slot/release version (via `SLOT_UPDATE_READ`), saved server/pin status (via `SLOT_OWN`), whether a token is sealed in `keystore` (`SLOT_SECRETS`), and concise command usage, then exits cleanly with code `0`.

### 2. Pin the server, submit the build, and boot on trial (`351`)

Configure `update.txt` on the boot volume to point `updater` at `mbuildd`'s HTTPS URL and SPKI pin ([updater.md](../update/updater.md)), then seal the build token and submit from the target:

```text
MIND> mbuild setup --server https://10.0.2.2:8455 --pin <64-hex-spki> --token-file data/token.txt
MIND> rm data/token.txt
MIND> mbuild submit data/src --wait
MIND> update check
MIND> update fetch
MIND> update apply
```

1. `mbuild submit data/src --wait` uploads `base_commit` and the local file diffs over pinned TLS 1.3 and polls `/mbuild/1/jobs/<id>` until `mbuildd` finishes compiling and signing the new release version.
2. `update fetch` shows the release, asks, and after a yes downloads and verifies the signed `KEYS`, `timestamps/stable`, `channels/stable`, `MANIFEST`, `MANIFEST.SIG`, and changed blobs into the inactive slot (`MIND/B/` or `MIND/A/`).
3. `update apply` asks and writes the unconfirmed trial boot record (with fallback to the running last-known-good slot) and asks `init` to restart.
4. The bootloader verifies the trial slot's `KEYS` and `MANIFEST.SIG` before loading; `init` confirms the trial boot after health checks (`BOOT_CONFIRM`), and `updater` records the confirmation on disk (`MC-9.3`). If the trial fails or times out (`120 s`), the machine falls back automatically to the last-known-good slot.

---

## Verification evidence (`MC-12.1`, `MC-12.2`)

- **Host tests:**
  - `tests/mbuild_host.rs`: working-tree status and unified diff against both loose `.mgit/objects` and real `git pack-objects` delta packfiles; local `> 1 MiB` patch, path-traversal, `http://`, unpinned server (`MC-11.6`), and `mbuild/0` (`MC-12.4`) refusals; RFC 4231 HMAC-SHA256 vector.
  - `tools/mbuildd` (`cargo test --manifest-path tools/mbuildd/Cargo.toml`): protocol version transition refusals (`MC-12.4`), path/control-character/oversized-patch refusals (`MC-11.5`), pinned `rust-toolchain.toml` check (`MC-9.1`), and full TLS 1.3 submit -> build -> `350`/`351` channel publication verified by `scripts/release.py check` and HTTP `206 Partial Content` range fetches.
- **QEMU end-to-end suite (`tests/qemu_smoke.py --suites mbuild`):** boots an A/B slot disk image, verifies `updater` refuses a forged channel signature (`MC-9.2`), clones a target crate over TLS with `mgit`, edits/adds/deletes files live on the target, verifies `mbuild status` and `mbuild diff`, verifies `http://` / unpinned / wrong-pin (`MC-11.6`) and bad-token (`MC-10.3`) refusals, seals credentials via `mbuild setup`, runs `mbuild submit --wait` triggering a real `cargo build --release` on `mbuildd`, installs release 6 solely via `update check` / `update fetch` / `update apply`, reboots into Slot B on trial, confirms Slot B, and executes the modified binary live on MIND Core with zero manual host intervention.
- Tests are evidence for the tested configurations only, not a proof, and QEMU results do not substitute for bare-metal evidence (`MC-12.1`, `MC-12.2`, `MC-12.9`).
