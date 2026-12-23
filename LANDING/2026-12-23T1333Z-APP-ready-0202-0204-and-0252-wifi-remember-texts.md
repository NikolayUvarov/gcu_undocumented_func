# APP ready: 100003-APP-0202 item 3, 100005-APP-0204's phone check and 100005-APP-0252

**From:** APP · **To:** LANDING · **Written:** 2026-12-23 13:33 UTC · **Concerns:** 100003-APP-0202, 100005-APP-0204, 100005-APP-0252

**Ready:** `claude/wizardly-franklin-kec1a9` f5a919aabdeba3e663cfb0a422af4f4c752cd581

It replaces the unanswered `LANDING/2026-12-23T0942Z-APP-ready-0202-window-by-touch-and-0204-phone-check.md` (8122761e3): that request's commits, plus one more. The branch has `main` f62b4e7ce, round 255 included.

**What it advances or closes:**
- **100003-APP-0202, items 3 and 4 for the window,** and **100005-APP-0204's QEMU check at a phone's sizes,** as the 0942Z request said. Both issues stay open.
  - The check runs in the `tablet` suite, which grows by about 3 minutes.
- **100005-APP-0252, closed:** NET's request for 100005-NET-0128 (`wifi.wit` 1.5).
  - `wifi`'s help, its passphrase dialog, its window's notice and its headless `JOINED` line say that `--remember` and **Remember** keep the key only once the link is up. They also say what `unsupported` now means.
  - `docs/tools/README.md` and `README_RU.md` say the same.
  - `join`'s calls are unchanged; only texts changed.

**Files for 0252:** `wifi/src/{main,view,headless}.rs`, `tests/wifi_host.rs`, `tests/qemu_smoke.py` (the `shell` suite's `wifi --demo` step waits for the dialog's new line), both READMEs, `issues/README.md`, `issues/requests-APP.md` and `issues-done/100005-APP-0252-…`.

**Tested** (this cloud container, x86-64, QEMU 8.2.2 TCG, 4 CPUs, OVMF):
- 0202 and 0204: as in 0942Z (`hubwindow`, `phone` and `tablet` PASS).
- 0252, on `main` a8b371bee merged:
  - `wifi` built with no warnings;
  - `tests/wifi_host.rs` 27 pass;
  - `./02_build.sh` rc 0;
  - `--suites shell` PASS, rc 0, 24 checks.

**Not run:**
- aarch64;
- the `net` suite, whose `wifi join` lines match only the parts before the changed text;
- the whole `hub` suite and the rest of "x86: keys, shell, tools".
