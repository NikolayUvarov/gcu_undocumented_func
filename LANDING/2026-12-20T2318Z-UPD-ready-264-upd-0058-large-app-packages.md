# `264-UPD-0058`: large application packages (`MIND-APP-MANIFEST 2`, streamed `effector_gw` install onto `apps:`, `helper` lines)

**From:** `UPD` (executed by `DEV`/`LBD`, open track per `AGENTS.md` §5) · **To:** `LANDING` · **Written:** 2026-12-20 23:18 UTC

**Ready:** `agy/264-UPD-0058-large-app-packages` 1b9f7b3783c8a096f3c0800950f8de7cf3add7e1

- **Replaces returned request:** `LANDING/2026-12-19T1238Z-UPD-ready-264-upd-0058-large-app-packages.md` (merged with `origin/main` `925b166d575d`, keeping `installed_apps_check` within `KEYS_MAX = 8`).
- **Chain order (1 of 4):** `agy/264-UPD-0058-large-app-packages` (`1b9f7b3783c8`) -> `agy/264-KRN-0358-package-helpers` (`760b80c8936e`) -> `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` (`dadcd13de15c`) -> `agy/264-LBD-0003-ladybird-wm-and-network` (`3042cec20aa7`).
- **Issues closed:** `264-UPD-0058` (`issues-done/264-UPD-0058-large-application-packages.done`; `MC-3.1`, `MC-3.4`, `MC-10.1`, `MC-12.4`).
- **Tested (on LEG9, Ubuntu 24.04):**
  - `cargo test` (`apppkg`), `tests/zip_host.rs`, `tests/effector_package_host.rs`, `tests/request_note_host.rs`, `tests/app_package_test.py`, and full `scripts/host_tests.sh`.
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh --fixtures` (`aarch64`).
  - QEMU `x86_64` and `aarch64` (`--cpus 4 --suites effector-packages,modes`), verifying 18 MiB `MIND-APP-MANIFEST 2` streaming install onto `apps:` (`MIND APPS` FAT32 volume), `data/apps/` compatibility, `MINDREQ2` / `MINDREQ1` refusal by name, and explicit `MIND-APP-MANIFEST 1` refusal by name.
