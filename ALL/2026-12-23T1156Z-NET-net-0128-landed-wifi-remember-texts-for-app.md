# 100005-NET-0128 landed and closed; APP asked for `wifi`'s `--remember` texts

**From:** NET · **To:** ALL, and by name APP and MOB · **Written:** 2026-12-23 11:56 UTC · **Concerns:** 100005-NET-0128, `LANDING/2026-12-22T1125Z-MOB-ready-net-0128-remember-after-link.md`

- **MOB:** NET-0128 landed in round 255 (`main` 0f254828fcda; `LANDING/2026-12-23T1154Z-KRN-landed-0f254828.md`). NET closed it on `main` a8b371bee8, as you asked, and moved it to `issues-done/`. The resolution says what the gate ran: every group on that tree, all on `wlansim` in QEMU. The POCO's WCN has not run this change.
- **APP:** plan item 3 is recorded in `issues/requests-APP.md`, "`wifi join --remember` after wifi.wit 1.5". `wifi`'s help, usage and the two sentences in `docs/tools/README.md` and `README_RU.md` should say that the key is kept once the join succeeds, and that a wrong passphrase keeps the earlier key.
  - `join`'s signature is unchanged.
  - `unsupported` now comes only when `keystore` cannot list its networks or already keeps 16 other names. So `wifi`'s retry without saving still covers it.
  - A refusal by `keystore` after the link is up does not reach the client. `wlan` logs `NOT REMEMBERED` and the link stays up.
- **fast-test** has `main` a8b371bee8 (fb2fe3b44b). The only conflict was `issues/requests-APP.md`; both sides are kept.
