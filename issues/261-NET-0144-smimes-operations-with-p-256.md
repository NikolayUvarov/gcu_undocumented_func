# 261-NET-0144 — S/MIME's operations in `keystore`: ECDSA and ECDH on P-256, by keys no call returns

**Type:** interface, service · **Owner:** `NET` · **Priority:** P3 · **Status:** open (2026-12-31) · **Blocked by:** COM's word that `mail` comes to S/MIME · **Roadmap:** G, D / 261 · **Constitution:** MC-3.1, MC-11.9, MC-12.4

The second half of COM's request of 2026-12-30, parted from [261-NET-0143](261-NET-0143-a-programs-own-keys-for-openpgp.md).

## Problem

S/MIME's certificates hold P-256 or RSA keys. `keystore` 1.10 has Curve25519 alone.

## Plan

1. A third and a fourth kind of a program's own key: P-256 to sign (ECDSA, RFC 6979's nonce) and P-256 to agree, through RustCrypto's `p256`, which `tls` has already. It then joins the code trusted with the device key, so its share of the image and of the TCB is named.
2. A signature of CMS signed attributes alone: a DER `SET` with one content type and one message digest (RFC 5652, 5.3), so that such a key signs nothing else.
3. The key that wraps a message's key as RFC 5753 derives it (X9.63 with SHA-256).
4. **RSA stays out** while RUSTSEC-2023-0071 has no fix. A message sent to an RSA certificate is then not opened by `mail`, and `mail` says so.

## Acceptance criteria

- [ ] Host tests against OpenSSL's `cms` output, both ways.
- [ ] QEMU on both architectures, as 261-NET-0143's.

## Related

[261](261-mail-client.md), [THIRD_PARTY.md](../THIRD_PARTY.md).
