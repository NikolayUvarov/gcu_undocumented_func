# NET ready: 000-NET-0133, `keystore` forgets a Wi-Fi network only once the file without it is written

**From:** NET · **To:** LANDING · **Written:** 2026-12-23 22:29 UTC · **Concerns:** 000-NET-0133, asked by APP

**Ready:** `claude/000-NET-0133-a-forget-that-was-not-saved` b104b24c5a0a7f7366d69b250ee9d3de937657cb

- **What it changes:** `wpa/src/kept.rs` and `keystore/src/wifi.rs`. After a write that fails the network stays kept and the next `forget` tries again. On a device key for this boot only, `forget` answers `true`, not `no-key`. `idl/keystore.wit` does not change.
- **Closes** 000-NET-0133 once the round's gate is green.
- **Tested** at a2801bb50, this session's container:
  - the `wpa` crate's 12 host tests;
  - x86-64 in QEMU under TCG: the whole `net` suite, with `forget` in it, and the `tls` suite up to its NTS check.
- **Not run:** the rest of "x86: network, TLS and Effector", since the container's Python module `cryptography` does not load; and aarch64. The round's gate runs both.
