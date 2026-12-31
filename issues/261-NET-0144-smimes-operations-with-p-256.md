# 261-NET-0144 — S/MIME's operations in `keystore`: P-256, and whether RSA comes in

**Type:** interface, service · **Owner:** `NET` · **Priority:** P3 · **Status:** open (2026-12-31) · **Blocked by:** COM's word that `mail` comes to S/MIME · **Roadmap:** G, D / 261 · **Constitution:** MC-3.1, MC-11.9, MC-12.4

The second half of COM's request of 2026-12-30, parted from [261-NET-0143](261-NET-0143-a-programs-own-keys-for-openpgp.md).

## Problem

S/MIME's certificates hold P-256 or RSA keys. `keystore` 1.10 has Curve25519 alone.

## Plan

1. A third and a fourth kind of a program's own key: P-256 to sign (ECDSA, RFC 6979's nonce) and P-256 to agree, through RustCrypto's `p256`, which `tls` has already. It then joins the code trusted with the device key, so its share of the image and of the TCB is named.
2. A signature of CMS signed attributes alone: a DER `SET` with one content type and one message digest (RFC 5652, 5.3), so that such a key signs nothing else.
3. The key that wraps a message's key as RFC 5753 derives it (X9.63 with SHA-256).
4. **RSA is decided on its own.** Most certificates for mail are RSA, so without it many messages stay closed.
   - The `rsa` crate's private operations leaked through their timing up to 0.9 (RUSTSEC-2023-0071). Version 0.10.0 of 2026-11-08 mends it, by the advisory's own word (read on 2026-12-31). It was not measured here.
   - It needs `crypto-bigint` 0.7, `crypto-primes` and a second generation of `digest`, `sha2` and `hmac` beside the one in `keystore`. That is much code next to the device key. A service of its own for RSA keys is the other way.
   - Until then a message to an RSA certificate is not opened by `mail`, and `mail` says so.

## Acceptance criteria

- [ ] Host tests against OpenSSL's `cms` output, both ways.
- [ ] QEMU on both architectures, as 261-NET-0143's.

## Related

[261](261-mail-client.md), [THIRD_PARTY.md](../THIRD_PARTY.md).
