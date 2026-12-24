# 264-UPD-0058 — Large application packages: the manifest's and ZIP's bounds, helper lines, a streamed install, and where they live

**Type:** `apppkg`, `libmind` `zip`, the updater, with EFF's gateway · **Owner:** `UPD`, coordinating `EFF`, `KRN` and `STO` (temporarily executed on `agy/264-UPD-0058-large-app-packages` at the maintainer's instruction, 2026-12-19) · **Priority:** P2 · **Status:** ready for landing (2026-12-19) · **Blocked by:** — · **Roadmap:** [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), [750-UPD-0019](750-UPD-0019-signed-application-packages.md) · **Constitution:** MC-3.11, MC-9.2, MC-9.4, MC-9.8, MC-12.4, MC-12.7

**Asked by:** DEV, 2026-12-11, for 264 · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-UPD.md`

## Problem

Ladybird's package is about 329 MB unpacked: `WebContent` alone is 94 MB, and there are more than 500 files. Four bounds in `main` refuse it.

1. **`apppkg`'s manifest:** `MIND-APP-MANIFEST 1` holds at most `FILES_MAX = 256` files and `MANIFEST_MAX` = 64 KiB. It has no line that names the helper programs a package's program may start.
2. **`mind::zip`'s limits:** 256 entries, 64 MiB an entry and 256 MiB in all.
3. **The gateway's buffer:** `effector_gw` reads the whole `.incoming.zip` into its 16 MiB heap, so it refuses an archive over 8 MiB (750-EFF-0008).
4. **The boot volume's room:** the FAT16 boot volume is 504 MiB and holds both boot slots, so it cannot hold such a package and its previous version.

## Plan

1. **`MIND-APP-MANIFEST 2`** replaces version 1, and version 1 is refused with a message naming it (AGENTS.md section 3: no compatibility code before the first release).
   - The bounds rise, for example to 4096 files and a 512 KiB manifest.
   - `helper` lines name the programs that 264-KRN-0358 may start. They describe and never grant (MC-3.11).
2. **Separate limits for a verified application package** in `mind::zip`, for example 4096 entries, 256 MiB an entry and 512 MiB in all. The default limits stay small.
3. **A streamed check and extraction,** so that no process holds the archive whole. This includes EFF's `package-begin`. When the work starts, that part goes to `requests-EFF.md`.
4. **Large packages live in `storefs`** or on a data partition, not on the FAT16 boot volume. When the work starts, STO's part goes to `requests-STO.md`.

## Progress and evidence (2026-12-19)

Implemented on `agy/264-UPD-0058-large-app-packages` under cross-track notices to `UPD/`, `EFF/`, `KRN/`, `STO/` and `ALL/` (`internal-dev-messages` `1a769c7e4`):

1. **`MIND-APP-MANIFEST 2` and `helper` lines** (`apppkg/src/lib.rs`, `scripts/app_package.py`, `apppkg/tests/fixture/`):
   - `FORMAT_LINE = "MIND-APP-MANIFEST 2"` and `PREFIX = b"MIND application package 2\0"`, with `MANIFEST_MAX = 512 KiB`, `FILES_MAX = 4096` and `HELPERS_MAX = 64`.
   - `MIND-APP-MANIFEST 1` (and signatures bearing the obsolete v1 prefix) is refused explicitly with `apppkg::Error::Version1`, whose message names `MIND-APP-MANIFEST 1` (`MC-12.4`, `MC-12.7`).
   - Optional sorted `helper <path>` lines follow the sorted `file` lines, describe the package's helper executables for `264-KRN-0358` without granting authority (`MC-3.11`), and are checked in `parse` via a zero-allocation two-pointer scan (`apppkg::Error::MissingHelper(line)` when a helper names a path not present among `file` lines; `Manifest::helpers()`, `helper_count()`, `has_helper(path)`).
2. **Verified package ZIP bounds and streamed reader** (`libmind/src/zip.rs`):
   - `Limits::default()` stays small (`256` entries, `64 MiB` per entry, `256 MiB` total); `Limits::PACKAGE` sets `4224` entries (`4096` files plus metadata/directories), `256 MiB` per entry and `512 MiB` total.
   - `StreamArchive` reads only the tail and central directory (`CENTRAL_MAX = 2 MiB`) from a `Source` and streams stored or deflated entries in `16 KiB` (`STREAM_CHUNK`) pieces through nibble-table CRC-32 and `inflate::inflate_from`.
3. **Streamed verification and extraction in `effector_gw`** (`effector_gw/src/package.rs`, `effector_gw/src/gateway.rs`, `effector_gw/src/main.rs`):
   - `package::ARCHIVE_MAX = 512 MiB`; `Host` keeps `.incoming.zip` open across `package_write` chunks, flushes once at commit, and runs `package::run_stream` over `IncomingZip` and streamed `AppsScope` handles (`WRITE_CHUNK = 16 KiB`) so neither the archive nor any payload file is buffered whole in `effector_gw`'s 16 MiB heap (`MC-9.2`, `MC-9.4`, `MC-9.8`). Any digest, signature, version or space refusal removes `.new-<version>` and `.incoming.zip` without switching `current`.
4. **Dedicated `apps:` FAT data volume (`MIND APPS`)** (`vfs_server/src/main.rs`, `init/src/main.rs`, `loader/src/main.rs`, `libmind/src/fs/volumes.rs`, `storefs/src/fs.rs`, `docs/api/README.md`, `docs/profile/bootstrap.md`):
   - `vfs_server` mounts a FAT partition or disk labelled `MIND APPS` as `apps:` (`VFS_VOLUMES` in `libmind::fs` and `storefs::fs`), writable only under `BADGE_USER` (which `init` scopes into `effector_gw`'s `SLOT_APPS`) and read-only for `loader` and applications. When `apps:` is mounted, `effector_gw` installs packages there and `loader` verifies and runs installed packages from `apps:` alone (for both `apps:<name>/<file>` and `data/apps/<name>/<file>`); without `MIND APPS`, both fall back to `data/apps/` on the boot volume.
5. **Verification evidence (`LEG9`, Linux WSL2, 4 CPUs; tests are evidence for these configurations, not proofs: MC-12.1, MC-12.2):**
   - Host suites: `apppkg/tests/package.rs` (8/8: `MIND-APP-MANIFEST 2` at exact `4096` files, `64` helpers and `524,288` bytes; `MIND-APP-MANIFEST 1` refused naming it; missing/unsorted/duplicate `helper` lines refused; `--no-default-features` check clean), `tests/app_package_test.py` (4/4), `tests/zip_host.rs` (10/10, including 1000-entry `StreamArchive` bounded-chunk test and 4000-round fuzzer), `tests/effector_package_host.rs` (7/7, including 18 MiB streamed install with `<= 16 KiB` write chunks and mid-stream `Space` rollback), `tests/effector_gateway_host.rs` (25/25), `scripts/host_tests.sh`, `tests/idl_test.py`.
   - Full target builds: `./02_build.sh` (`x86_64`, 168 files) and `ARCH=aarch64 ./02_build.sh --fixtures` (`aarch64`).
   - QEMU (`x86_64` and `aarch64`, 4 CPUs): `--suites effector-packages,modes,update` passed on both architectures (`18 MiB` `MIND-APP-MANIFEST 2` archive with `helper worker.elf` streamed through `effector_gw`'s 16 MiB heap onto a `MIND APPS` FAT32 VirtIO disk, verified and executed via `apps:bigapp/m.elf` and `data/apps/bigapp/m.elf`; `MIND-APP-MANIFEST 1` refused naming `MIND-APP-MANIFEST 1` in both `effector_gw` and `loader`; `750-EFF-0008` `effector_packages_check`, `750-KRN-0169` `installed_apps_check` and `351` `update` green).

## Acceptance criteria

- [x] Host tests:
  - a manifest of version 2 at its bounds is read;
  - version 1 is refused with its name;
  - a `helper` line naming a file that the package does not hold is refused.
- [x] A QEMU test installs a package larger than 16 MiB through the gateway without reading it whole.

## Related

- [750-UPD-0019](750-UPD-0019-signed-application-packages.md), 750-EFF-0008.
- [264-KRN-0358](../issues-done/264-KRN-0358-a-packages-own-helper-programs.done).
