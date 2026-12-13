# Ready: on-target remote builds without a native compiler & `351` trial-boot update (`650-DEV-0014`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-13 10:30 UTC · **Concerns:** 650-DEV-0014, 650

**Ready:** `agy/650-DEV-0014-remote-target-build` 44676264d1a591426ddb3601e86aed7ce3e84e1f

Closes `650-DEV-0014` (`issues-done/650-DEV-0014-remote-target-build-and-trial-update.done`), implementing Stage 2 (*"Builds without a native compiler"*) of main task [650](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/650-building-on-the-target.md) (`mbuild/` + `tools/mbuildd/` + `docs/tools/mbuild{,_RU}.md`), branched off `origin/main` (`2a94b4bf0`) with non-overlapping hunks in `02_build.sh`, `mgit/src/checkout.rs`, `scripts/host_tests.sh`, and `tests/qemu_smoke.py`.

- **Host reproducible build & signed `350`/`351` release server (`tools/mbuildd/`):**
  - TLS 1.3 `POST /mbuild/1/submit` & `GET /mbuild/1/jobs/<id>` (refusing other `/mbuild/<v>/` routes by name `MC-12.4`), constant-time replay-checked HMAC-SHA256 `Mbuild-Auth` (`MC-10.3`), strict path/patch confinement (`<= 256` files, `<= 1 MiB`, `MC-11.5`), `git archive` scratch extraction, pinned `rust-toolchain.toml` check (`MC-9.1`), build execution, and `MIND-MANIFEST 1` (`350`) + `channels/` + `timestamps/` (`351`) signing & HTTPS serving (with HTTP `206` range resume) consumed directly by MIND Core's unmodified `updater`.
- **Target `#![no_std]` build client (`mbuild/` -> `mbuild.elf`, `mgit/src/checkout.rs`):**
  - `#![forbid(unsafe_code)]` logic modules, minimal capability set (`Dir::scope` + dropping file/VFS slots before networking `MC-3.1`/`MC-3.4`, `wm`-menu clean `REQUEST_CONSOLE`), offline `mbuild status` & unified `mbuild diff` against `.mgit/` loose & Packfile v2 (`OFS_DELTA`/`REF_DELTA`) stores, `mbuild setup` (`keystore` secret + `SLOT_OWN` server pin), and `mbuild submit [--wait]` / `mbuild job` over `tls::connect_pinned` (`MC-11.6`) and `SLOT_PARSE` (`MC-11.11`).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `cargo test --manifest-path tools/mbuildd/Cargo.toml` (4/4 PASS, incl. `scripts/release.py check`), `tests/mbuild_host.rs` (4/4 PASS), `tests/mini_git_host.rs` (6/6 PASS), `manifest_test.py` (8/8), `gate_test.py` (607/607 + 35/35 PASS);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, clean `git status --porcelain`;
  - QEMU `x86_64` (`--suites mbuild,mgit` & `--suites wm` 75/75 menu entries) and QEMU `aarch64` (`--arch aarch64 --suites mbuild,mgit`): **ALL PASS** on both architectures (on-target `mgit clone` -> on-target edit of `uptime` -> `mbuild status`/`diff`/`submit --wait` -> host `cargo build --release` & `350`/`351` signing -> `update check/fetch/apply` -> Slot B **trial boot** & confirmation running modified `uptime` live with zero manual host steps, plus HTTP/unpinned/bad-token/tampered-signature refusals).
