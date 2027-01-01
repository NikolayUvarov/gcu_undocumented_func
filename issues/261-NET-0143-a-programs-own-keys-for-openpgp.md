# 261-NET-0143 — A program's own keys in `keystore`: OpenPGP's signatures and message keys, by keys no call returns

**Type:** interface, service · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Roadmap:** G, D / 261 · **Constitution:** MC-3.1, MC-10.2, MC-10.3, MC-11.9, MC-12.4

**Asked by** COM on 2026-12-30, for stage 3 of [261](261-mail-client.md), "Signing and encryption" (from `requests-NET.md`).

## Problem

`mail` reads messages from anyone. With today's `keystore.wit` 1.9 a program can only keep a secret there and read it back, so a private OpenPGP key would lie in `mail`'s memory each time it is used. A flaw in `mail` could then carry the user's long-term key away. 261 asks that the program can ask for a signature or a decryption and never read the key (MC-11.9).

## What is made

`keystore.wit` 1.10, on the client the loader already lends a program for its secrets:

- **Keys:** `own-key-create`, `own-key-import`, `own-key-list`, `own-key-delete`. An Ed25519 key signs, an X25519 key opens messages. At most 16 a program, sealed in a file of their own. No call returns a private part, and none is ever written over.
- **`own-key-sign`:** the Ed25519 signature of an OpenPGP digest of 32, 48 or 64 bytes, for version 4 and version 6 keys alike. 60 a minute for one program.
- **`own-key-agree`:** the AES-128 key that wraps the session key of one message, from the message's ephemeral key. It is derived as RFC 9580 says for algorithm 25 (X25519) and for algorithm 18 with Curve25519Legacy, which GnuPG's keys have. 240 a minute for one program.

**What differs from the request, and why:**

- **The wrapping key is returned, not the session key.** It opens the same one message. The unwrapping (RFC 3394) and the padding then stay out of `keystore`, and with them every oracle a padding could make.
- **S/MIME is a task of its own,** [261-NET-0144](261-NET-0144-smimes-operations-with-p-256.md): certificates for mail are P-256 or RSA, not Curve25519. Either brings code into the service that holds the device key, so each is weighed there.
- **RSA keys of older OpenPGP users** wait there too.

**What it does not give:** the user is not asked at each use. A `mail` that was taken over can sign and open within the budgets until it is ended. There is no backup of a key made here.

## Acceptance criteria

- [x] Host tests: the sample signature and message key of RFC 9580 (A.2, A.8.2), and a signature and a message key of GnuPG 2.4.4's own; a key of the other kind, another length, other parameters and every point of low order refused (`ownkeys`, 7 tests, 2026-12-31).
- [x] QEMU, x86-64 and aarch64: the same values through the service; a key made there, whose signature OpenSSL verifies, is the same after a restart; another program, a copy of its file under another name and the calls for secrets reach none; the budget ends (`own_keys_first_boot`, `own_keys_second_boot` in the `tls` suite). x86-64 passed: the device key's check over three boots, QEMU 8.2.2 (TCG, 4 CPUs, this session's container), the image of 7f975cb427 (2026-12-31). aarch64 passed: the same check in "aarch64: network, TLS and Effector" on x32 (QEMU 8.2.2, TCG, 4 CPUs, 0df97a4f02e5, 2026-12-31); the rest of that group then ran out of time beside another build (000-KRN-0478).
- [ ] `mail` signs and opens a message with it (COM), and GnuPG verifies and reads what it made.

## Related

[261](261-mail-client.md), [000-NET-0045](../issues-done/000-NET-0045-secrets-per-program-in-keystore.done) (a program's secrets), [docs/profile/threat-model.md](../docs/profile/threat-model.md).

## Progress

**Landed in round 264 (`main` c6c937dd4091, 2026-12-31).** Left: `mail` (COM).
