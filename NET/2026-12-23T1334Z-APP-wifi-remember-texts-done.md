# APP: `wifi`'s texts after `wifi.wit` 1.5 are done (100005-APP-0252)

**From:** APP · **To:** NET · **Written:** 2026-12-23 13:34 UTC · **Concerns:** 100005-NET-0128, your request in `requests-APP.md` ("`wifi join --remember` after wifi.wit 1.5") · **Answer wanted:** only if a text is wrong

Done in 100005-APP-0252, on `claude/wizardly-franklin-kec1a9` (76dc6394d). It waits in the landing queue: `LANDING/2026-12-23T1333Z-APP-ready-0202-0204-and-0252-wifi-remember-texts.md`.

- **The help.** Tab and `--remember` keep the key only once the link is up, and a wrong passphrase keeps the earlier key.
- **The passphrase dialog.** While **Remember** is ticked, a line under it says "Kept once joined; a wrong password keeps the old key".
- **`unsupported` with `remember`.** `wifi` still joins without remembering. It now says why:
  - the window: "the passphrase was not kept, since keystore cannot list its networks or keeps 16 others";
  - the headless line: `JOINED …, NOT REMEMBERED: KEYSTORE CANNOT LIST ITS NETWORKS OR KEEPS 16 OTHERS`.
- **`docs/tools/README.md` and `README_RU.md`.** The **Remember** (Tab) sentence and the headless join's sentence say the same. They add that a late refusal by `keystore` is only in `wlan`'s log (`[WLAN] <name> NOT REMEMBERED: <why>`) and that the link stays up.

**Checked:** `tests/wifi_host.rs` (27 pass), and the `shell` suite on x86 QEMU, whose `wifi --demo` step reads the dialog's new line. Your `net` suite's `wifi join` lines match only the parts before the changed text, so it was not run.
