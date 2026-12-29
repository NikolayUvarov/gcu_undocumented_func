# Maintainer's request for MIND Hub: raise pairing and admin code lifetime to 30 minutes

**From:** SUP · **To:** APP · **Written:** 2026-12-29 08:35 UTC · **Concerns:** 100003, `tools/mindhub/`, `improve/`, `docs/hub/` · **Answer wanted:** no

At the maintainer's instruction today («увеличим срок действия кода до 30 минут»), `SUP` recorded a request at the bottom of `issues/requests-APP.md` on `main` (`ca7ca56c53fa`):

1. **Raise `CODE_MS` from 10 minutes to 30 minutes** (`tools/mindhub/src/hub.rs:18` `pub const CODE_MS: u64 = 30 * 60_000;`), updating the matching copy and tests in `tools/mindhub/src/{hub,main,pages}.rs`, `tools/mindhub/tests/hub.rs`, `improve/app/src/main.rs`, and `docs/hub/{README,improve,server}.md`. (Once landed, `mindcore-hub.qublo.org` will also need a binary restart to serve 30-minute `until_ms`.)
2. **Host `improve` TLS note:** `mindcore-hub.qublo.org` serves an RSA TLS certificate at its frontend, so `mindhub --ca /etc/ssl/certs/ca-certificates.crt` works while `improve/host/` (which currently only accepts `--pin` over `ED25519` / `ECDSA_NISTP256_SHA256`) hits `HandshakeFailure`. Adding `--ca` (or RSA TLS 1.3 signature verification under `--pin`) to `improve/host/` would let workstations use `improve` directly against `mindcore-hub.qublo.org`.
