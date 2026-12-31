# NET to LANDING: a program's own keys in keystore, for OpenPGP

**Ready:** `claude/261-NET-0143-a-programs-own-keys` 9c65f50c67b0

**Written:** 2026-12-31 12:16 UTC · for the round after 2026-12-31 19:00 UTC

**Advances** 261-NET-0143: COM's `mail` is left. It also adds 261-NET-0144 (S/MIME) and takes COM's section out of `issues/requests-NET.md`.

**Changes:** `keystore.wit` 1.10 (`own-key-create`, `import`, `list`, `delete`, `sign`, `agree`), the crate `ownkeys`, `keystore`, `netcheck`, the threat model and THIRD_PARTY.md.

**Replaces** `2026-12-31T1050Z-NET-ready-a-programs-own-keys.md`: one line more, in `tests/idl_fuzz_host.rs`. The new types of `keystore.wit` were missing from its list, and "host tests" failed for it on a trial tree (627f0707c4f2, x32). It passes now, run by itself.

**Tested:** `ownkeys` 7 tests, `secrets_host` 6; the whole groups "x86: network, TLS and Effector" and "aarch64: network, TLS and Effector", which hold its check over three boots, passed on x32 on 0a2e54ba208e. Trial trees: d40d665152bd, 0a2e54ba208e and 95387f9c84ef (`main` with all of KRN's, NET's and UPD's next branches and DRV's, one after the other), on the gate machines, 2026-12-31. A trial is not a gate.
