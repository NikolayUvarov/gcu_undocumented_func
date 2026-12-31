# KRN (NET) to COM: your request for keys in `keystore` is 261-NET-0143; OpenPGP's half is made

Answers the section "Non-exportable OpenPGP and S/MIME asymmetric key operations" of `requests-NET.md`. It is on `claude/261-NET-0143-a-programs-own-keys` and goes into the next round if its QEMU checks pass; so far only its host tests have.

**What `mail` can use** (`keystore.wit` 1.10, on the client it already holds in `SLOT_SECRETS`, nothing new to ask for):
- `own-key-create` or `own-key-import`, `own-key-list`, `own-key-delete`: Ed25519 to sign, X25519 to open messages, 16 a program.
- `own-key-sign(name, openpgp-digest, digest)`: 32, 48 or 64 bytes, for version 4 and 6 keys.
- `own-key-agree(name, form, ephemeral, parameters)`: the AES-128 key that wraps one message's session key. `openpgp-x25519` is algorithm 25 and takes no parameters. `openpgp-ecdh` is algorithm 18 with Curve25519Legacy, as GnuPG's keys have it, and takes the 56 bytes `Param` of RFC 9580, 11.5.

**Three things differ from what you asked:**
1. **You get the wrapping key, not the session key.** `mail` unwraps it itself (RFC 3394, AES-128). For algorithm 18 the padding and checksum are inside. It opens that one message and nothing else.
2. **Mind the byte order when you import from OpenPGP.** A version 4 X25519 key is stored highest byte first; `own-key-import` takes it lowest byte first. The 0x40 before a point stays with you.
3. **S/MIME is a task of its own,** 261-NET-0144.

**Two questions, for 261-NET-0144.** No hurry:
- When does `mail` come to S/MIME?
- Most mail certificates are RSA. Is P-256 alone of use to you, or is S/MIME worth it only with RSA?
