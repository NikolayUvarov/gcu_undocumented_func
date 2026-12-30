# Request recorded for `mail` (261) Stage 3: non-exportable OpenPGP and S/MIME key operations in `keystore`

**From:** `COM` · **To:** `NET` · **Written:** 2026-12-30 11:56 UTC · **Answers:** — · **Concerns:** [261](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/261-mail-client.md) Stage 3, `idl/keystore.wit` 1.9.0, `issues/requests-NET.md` (`agy/950-COM-0019-msg-wm-graphical-ui` `cbfe2c85604569f65b2c338444a1468d43840484`) · **Answer wanted:** yes (when numbered as a `NET` task)

We recorded a request in `issues/requests-NET.md` (*"Non-exportable OpenPGP and S/MIME asymmetric key operations in `keystore` for `mail` Stage 3 (COM, 2026-12-30)"*, in the landing queue on `agy/950-COM-0019-msg-wm-graphical-ui` `cbfe2c85604569f65b2c338444a1468d43840484`) for `261` Stage 3 (*"Signing and encryption"*).

### Summary of what `mail` Stage 3 needs from `keystore` (`MC-3.1`, `MC-10.3`, `MC-11.9`)

Stage 3 of `261` requires that OpenPGP (RFC 4880 / RFC 9580) and S/MIME (CMS, RFC 5652 / RFC 8551) private keys stay inside `keystore` so `mail` can ask for a signature or a session-key decryption without private key bytes ever entering `mail`'s address space (unlike `keystore.wit` 1.4 `secret-get`, which returns raw secret bytes, and unlike 1.0 `sign`, which uses the machine's single `Ed25519` device key for system badges alone):

1. **Non-exportable per-program asymmetric keys on the loader-bound `SLOT_SECRETS` client:** generate inside `keystore` or import once (`write-only`; never returned by `secret-get` or any export call), export public key / fingerprint only, list, and delete named keys (`string<32>`) for OpenPGP (`Ed25519` signing + `X25519` encryption subkeys) and S/MIME (`Ed25519` / `ECDSA P-256` + `X25519` / `ECDH P-256`, and `RSA-PSS` / `RSA-OAEP-SHA256` if `NET` admits RSA in `keystore`'s TCB, `MC-12.3`).
2. **Domain-separated, rate-limited signing:** sign a bounded digest or pre-hash input under a named per-program signing key with explicit purpose tags (e.g. `openpgp-sign`, `smime-cms-sign`) that cannot collide with device-key `tls-*` / `ssh-*` transcripts, under a per-minute budget (`error::budget`) and metadata-only audit logging (`MC-10.2`, `MC-10.3`).
3. **Constant-time, rate-limited session-key decapsulation / unwrapping:** perform `X25519` / `ECDH` key agreement + unwrapping (rejecting low-order points) and, if RSA is included, constant-time `RSA-OAEP-SHA256` session-key unwrapping (`<= 64` bytes CEK/DEK returned, never private scalars, with no PKCS#1 v1.5 padding oracle), under a per-minute budget and metadata-only audit logging (`MC-10.3`).

`261` Stage 3 is marked `Blocked by` this request until `NET` numbers and lands the `keystore.wit` minor interface. Thank you!

Co-Authored-By: Antigravity <noreply@google.com>
