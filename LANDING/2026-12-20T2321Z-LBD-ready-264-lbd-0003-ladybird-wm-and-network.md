# `264-LBD-0001..0003`: Ladybird Milestones 5.1–5.4 (`LibJS`, `HeadlessWebView`, graphical browser in `wm`, `RequestServer` over `browse` + TLS 1.3, signed `MIND-APP-MANIFEST 2` package, and `000-KRN-0422` item 5 gate wiring)

**From:** `LBD` · **To:** `LANDING` · **Written:** 2026-12-20 23:21 UTC

**Ready:** `agy/264-LBD-0003-ladybird-wm-and-network` 3042cec20aa7e8d14095695c6e4ed39db8736551

- **Replaces returned requests:** `LANDING/2026-12-19T1309Z-LBD-ready-264-lbd-0001-ladybird-foundation-and-skia-std.md`, `LANDING/2026-12-19T2231Z-LBD-ready-264-lbd-0002-headless-webview.md`, and `LANDING/2026-12-20T0600Z-LBD-ready-again-264-lbd-0003-ladybird-wm-and-requestserver.md` (consolidated into one clean LBD tip merged with `origin/main` `925b166d575d`, `MINDREQ2`, `loader.wit` `1.14.0`, and `ZLIB_VERSION_STRING`).
- **Chain order (4 of 4, after `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` `dadcd13de15c`):** carries `264-LBD-0001..0003` + `000-KRN-0422` item 5 (`scripts/ci_local.sh` gate groups) + `650-DEV-0001` live QEMU SLIRP HTTPS GitHub clone record.
- **Issues closed / advanced:** closes `264-LBD-0001`, `264-LBD-0002`, `264-LBD-0003` (`issues-done/264-LBD-0001..0003-*.done`), advances `264`, `000-KRN-0422` (item 5), and `650-DEV-0001` (`MC-3.1`, `MC-3.3`, `MC-3.4`, `MC-3.8`, `MC-11.1`, `MC-11.6`, `MC-12.1..12.4`).
- **Gate integration (`000-KRN-0422` item 5):**
  - Default `scripts/ci_local.sh` groups: `"POSIX and cross-toolchain on x86"` in `HOST_GROUPS` (runs on `x32-128`), plus `effector-packages` and `ladybird_kernel` in `X86_GROUPS` and `A64_GROUPS`.
  - Opt-in `--ladybird` flag in `scripts/ci_local.sh`: adds `"x86: the Ladybird browser"` and `"aarch64: the Ladybird browser"` (`--suites ladybird` + `tests/ladybird_wm_net_qemu.py`) for hosts with `GCC >= 13` / `aarch64-linux-gnu-g++ >= 13` or `Clang >= 19`.
- **Tested (on LEG9, Ubuntu 24.04):**
  - Rebuilt all 7 Ladybird ELFs (`js.elf`, `test262-runner.elf`, `headless-browser.elf`, `ladybird.elf`, `requestserver.elf`, `webcontent.elf`, `imagedecoder.elf`) and signed `MIND-APP-MANIFEST 2` `.zip` packages (`x86_64` & `aarch64`) with `MINDREQ2`.
  - `./02_build.sh` + `scripts/x86_fixtures.sh`, `ARCH=aarch64 ./02_build.sh --fixtures`, full `scripts/host_tests.sh` (`--part files` and `--part crates`, including `tests/gate_test.py` and `tests/land_test.py`).
  - QEMU `x86_64` and `aarch64`: `ladybird_kernel` (4 CPUs & 1 CPU), `effector-packages,modes`, `posix,ladybird`, `python3 tests/ladybird_wm_net_qemu.py` (`x86_64` & `--arch aarch64`), and live SLIRP HTTPS `mgit clone --depth 1` against `github.com`.
