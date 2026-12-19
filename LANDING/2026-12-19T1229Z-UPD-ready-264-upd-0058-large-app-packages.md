# Landing request: 264-UPD-0058 — Large application packages (`MIND-APP-MANIFEST 2`, helper lines, streamed install, `apps:` volume)

**From:** DEV (temporarily executing `264-UPD-0058` at the maintainer's instruction of 2026-12-19) · **To:** LANDING · **Concerns:** 264-UPD-0058, 264-KRN-0358, 750-UPD-0019, 750-EFF-0008, 264

**Ready:** `agy/264-UPD-0058-large-app-packages` d8a3c1cf99a294d8c4c88544a82dcd246f7796f8

## What it advances / completes

- **`264-UPD-0058`** (all acceptance criteria met; cross-track notices posted in `internal-dev-messages` `1a769c7e4`; unblocks `264-KRN-0358` and `264` Ladybird packaging):
  1. **`MIND-APP-MANIFEST 2`** (`apppkg/src/lib.rs`, `scripts/app_package.py`, `apppkg/tests/fixture/`): raises bounds to `MANIFEST_MAX = 512 KiB`, `FILES_MAX = 4096` and `HELPERS_MAX = 64` (`PREFIX = b"MIND application package 2\0"`), refuses `MIND-APP-MANIFEST 1` explicitly by name (`apppkg::Error::Version1`, `MC-12.4`, `MC-12.7`), and adds sorted `helper <path>` lines verified in `parse` (zero-alloc two-pointer check against `file` lines, `Error::MissingHelper(line)`, `MC-3.11`).
  2. **`mind::zip::Limits::PACKAGE` and `StreamArchive`** (`libmind/src/zip.rs`): keeps `Limits::default()` unchanged (`256` entries, `64 MiB` entry, `256 MiB` total), adds `Limits::PACKAGE` (`4224` entries, `256 MiB` entry, `512 MiB` total), and streams ZIP central-directory verification and stored/deflate entry extraction in `16 KiB` chunks from a random-access `Source`.
  3. **Streamed check and extraction in `effector_gw`** (`effector_gw/src/package.rs`, `effector_gw/src/gateway.rs`, `effector_gw/src/main.rs`): raises `ARCHIVE_MAX` to `512 MiB` and streams `.incoming.zip` and payload writes (`WRITE_CHUNK = 16 KiB`) without holding archives or payload files whole in `effector_gw`'s 16 MiB heap (`MC-9.2`, `MC-9.4`, `MC-9.8`).
  4. **Dedicated `apps:` FAT data volume (`MIND APPS`)** (`vfs_server/src/main.rs`, `init/src/main.rs`, `loader/src/main.rs`, `libmind/src/fs/volumes.rs`, `storefs/src/fs.rs`, `docs/api/README.md`, `docs/profile/bootstrap.md`): mounts `MIND APPS` FAT partitions/disks as `apps:`, scopes `SLOT_APPS` to `apps:` when mounted (else `data/apps/` on the boot volume), and verifies installed packages from `apps:` in `loader`.

## What was tested, and where

- **Machine:** `LEG9` (Linux WSL2, x86_64, 4 CPUs per QEMU guest).
- **Host tests:**
  - `cargo test --manifest-path apppkg/Cargo.toml` (8/8, including `MIND-APP-MANIFEST 2` at exact `4096` files, `64` helpers and `524,288` bytes, `MIND-APP-MANIFEST 1` refused by name, and missing/unsorted/duplicate `helper` refusals) + `cargo check --manifest-path apppkg/Cargo.toml --no-default-features`
  - `python3 tests/app_package_test.py` (4/4)
  - `tests/zip_host.rs` (10/10, including 1000-entry `StreamArchive` bounded-chunk test and 4000-round fuzzer)
  - `tests/effector_package_host.rs` (7/7, including 18 MiB streamed install with `<= 16 KiB` write chunks and mid-stream `Space` rollback) and `tests/effector_gateway_host.rs` (25/25)
  - Full `scripts/host_tests.sh` and `python3 tests/idl_test.py` (all green).
- **Target builds & QEMU suites:**
  - `./02_build.sh` (`x86_64`, 168 files) and `ARCH=aarch64 ./02_build.sh --fixtures` (`aarch64`).
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --suites effector-packages,modes,update` (all PASS; plus `effector_packages_check` in `effector` PASS).
  - `python3 tests/qemu_smoke.py --arch aarch64 --suites effector-packages,modes,update` (all PASS: 18 MiB `MIND-APP-MANIFEST 2` archive with `helper worker.elf` streamed through `effector_gw`'s 16 MiB heap onto `apps:` FAT32 VirtIO disk, verified and executed via `apps:bigapp/m.elf` and `data/apps/bigapp/m.elf`; `MIND-APP-MANIFEST 1` refused naming it in both `effector_gw` and `loader`).
