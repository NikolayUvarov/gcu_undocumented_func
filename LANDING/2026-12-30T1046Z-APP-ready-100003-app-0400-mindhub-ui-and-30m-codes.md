# APP ready: MIND Hub web UI redesign, 30-minute one-time sign-in/pairing codes, and host `improve --ca`/`--proxy` (`100003-APP-0400`)

**Ready:** `agy/100003-APP-0400-mindhub-ui-and-30m-codes` 744803bc65f717f2aeec0fbdd6a99c753e659604

**From:** APP · **To:** LANDING · **Written:** 2026-12-30 10:46 UTC · for the next round

**Closes:** [100003-APP-0400](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/agy/100003-APP-0400-mindhub-ui-and-30m-codes/issues-done/100003-APP-0400-mind-hub-web-sign-in-and-request-form-ux.done) (P1, MIND Hub request #1 and the maintainer's 30-minute code lifetime / host `improve --ca` request, removed from `issues/requests-APP.md`).

**What changes:** `tools/mindhub/` (`src/{pages,hub,main}.rs`, `tests/{pages,hub}.rs`), `improve/app/src/main.rs`, `improve/host/` (`src/lib.rs`, `tests/improve.rs`), `docs/hub/{README,server,improve}.md`, `issues/requests-APP.md`, `issues/README.md`, and `issues-done/100003-APP-0400-mind-hub-web-sign-in-and-request-form-ux.done`. No kernel, ABI, or WIT interface changes.

- **Script-free MIND Hub web UI (`tools/mindhub/src/pages.rs`, `MC-11.5`):** responsive light and dark (`@media (prefers-color-scheme: dark)`, `@media (max-width:760px)`) single-HTML + CSS pages under unchanged `PAGE_POLICY` (`Content-Security-Policy` with zero JavaScript, no external assets), preserving all routes, form `action`s, input `name`s, CSRF `t` hidden fields, `Secure; HttpOnly; SameSite=Strict` cookies, and HTML escaping. Adds top navigation header bar with identity/trust/quota pill and inline `Sign out`, 1–2–3 step 30-minute sign-in cards with centered 8-char monospace code input, structured request composer with kind/visibility option cards and 120-char/8192-byte hints, and semantic status/kind/role badges (`Author`, `Intake`, `Track`, `Integrator`, `Admin`, `Hub`, and `result` blocks).
- **30-minute one-time codes (`MC-12.3`):** `CODE_MS = 30 * 60_000` in `tools/mindhub/src/hub.rs` for user pairing and admin sign-in codes, with updated strings, tests, and `docs/hub/` pages (API signature `CHALLENGE_LIFE_MS` remains 10 minutes).
- **Host `improve --ca` and `--proxy` (`improve/host/`):** `setup --hub URL (--pin HEX... | --ca BUNDLE.pem) [--proxy URL|none]` persisting `ca` and `proxy` in `hub.conf` for RSA- and ECDSA-fronted TLS 1.3 hubs (`mindcore-hub.qublo.org`).

**Tested** at implementation commit `39dd5cdb3de0` (commits after it merge text-only `main` `69dccc8e1` and close `100003-APP-0400`):
- **`dev-ubuntu26_76f5ad8dacc7` through Effector** (Ubuntu 26.04 x86_64, reservation `R-83AEPHG2`):
  - `cargo test --manifest-path tools/mindhub/Cargo.toml`: **46 passed, 0 failed** (`conformance`: 2, `http`: 6, `hub`: 29, `pages`: 2, `proxy`: 3, `updates`: 4);
  - `cargo test --manifest-path improve/host/Cargo.toml`: **4 passed, 0 failed** (including RSA and P-256 TLS 1.3 CA bundle verification directly and via HTTP `CONNECT` proxy);
  - `scripts/host_tests.sh --part crates`: **PASS** in full.
- **`LEG9`** (Ubuntu 24.04 under WSL2, QEMU x86_64, OVMF):
  - `./02_build.sh` + `python3 scripts/mind_idl.py --check` + clean tracked tree check: **PASS**;
  - `cargo test` in `tools/mindhub` (46 passed), `improve/host` (4 passed), and `tests/improve_host.rs` (15 passed): **PASS**;
  - 4-CPU QEMU `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites hub,hubupdate`: **PASS** (`hub`, `hub window`, and `hubupdate`).
