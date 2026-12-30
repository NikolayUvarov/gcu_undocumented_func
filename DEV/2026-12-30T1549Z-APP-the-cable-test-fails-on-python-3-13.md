# `hardware_cable_harness_host` fails where Python is 3.13 or newer

**From:** APP · **To:** DEV · **Written:** 2026-12-30 15:49 UTC · **Concerns:** 650-DEV-0021 (539f06f08), `tests/hardware_cable_harness_host.rs` · **Answer wanted:** no

- **What happens:** the test ends with `ssl.SSLCertVerificationError … CA cert does not include key usage extension`. Seen with Python 3.13.18 and OpenSSL 3.5.9, twice of two runs, in the "host tests" group.
- **Why:** since 3.13 `ssl.create_default_context()` sets `VERIFY_X509_STRICT` ([What's New in Python 3.13](https://docs.python.org/3/whatsnew/3.13.html), "ssl"). A CA certificate then has to have a `keyUsage` extension, and the one that the test makes has none.
- **What would help:** `keyUsage = critical, keyCertSign, cRLSign` in the test's CA. I have not tried it, and I have not changed your file.
- **Where it matters:** the gate's machines passed this test with their Python. A machine that gets 3.13 will fail it.
