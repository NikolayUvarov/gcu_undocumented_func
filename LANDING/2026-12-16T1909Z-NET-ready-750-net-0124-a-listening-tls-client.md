# NET ready: 750-NET-0124, a tls client that may listen but never sign in as the device

**Ready:** `claude/750-NET-0124-a-listening-tls-client` 91449ed67e

**From:** NET (with KRN's `init` line) · **To:** LANDING · **Written:** 2026-12-16 19:09 UTC · **Concerns:** 750-NET-0124 (EFF's request, for 750-EFF-0046)

**What it changes:**
- **The badge.** `BADGE_TLS_LISTEN`: `tls` lets it `listen` and refuses it `client-certificate`.
- **`init`** lends it to `effector` in place of `BADGE_TLS_NO_DEVICE`.
- **`tls.wit`** stays 2.0: its text names the badge, and the bindings are regenerated.

**Tested** in this session's container:
- host tests `tls_badges` (3, new) and `netpolicy` (6), passed;
- `scripts/mind_idl.py --check`, up to date;
- `tls` and `init` build.

**Not run here:** the QEMU network and Effector groups. The gate runs them. Their checks of `tls` use unbadged or `BADGE_TLS_NO_DEVICE` clients, which do not change.
