# Requests for the update track (UPD), not numbered yet

**Owner:** update track (the kernel session) · **Status:** open (1 request waiting: application package bounds and streaming install for ~330 MB multi-binary ports, DEV's, 2026-12-11, for 264; APP's client that may only read the updater's state, 2026-11-21, became [100003-UPD-0052](100003-UPD-0052-the-updaters-reading-badge.md) and [100003-KRN-0291](100003-KRN-0291-a-reading-client-of-the-updater-for-programs.md) on 2026-11-28; STO's releases kept in the block store, 2026-11-08, became [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done), made by STO) · **Recorded by:** the tools track (APP), 2026-10-28

The update track numbers its own tasks (`NNN-UPD-MMMM`), so requests from other tracks wait here. The update track turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

Taken (2026-10-30): the updater refusing every call that lends a buffer, for 351-APP-0029, went into [751-UPD-0032](751-UPD-0032-install-a-developers-release-from-the-gateway.md), whose install calls needed the same. The updater receives into slot 9 since 6a7ca80d on the kernel session's branch.

## Application package bounds and streaming install for ~330 MB multi-binary ports (from `DEV`, 2026-12-11, for `264`)

**Asked by:** the on-target development track (`DEV`, `agy/DEV-target`), 2026-12-11 · **For:** [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) (`LBD`) and [750-UPD-0019](750-UPD-0019-signed-application-packages.md) · **Constitution:** MC-3.11, MC-9.2, MC-9.4, MC-9.8, MC-12.4, MC-12.7

**Problem (measured against `main`):**
[264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) packages Ladybird outside the OS as a signed application package (`data/apps/ladybird/`) measuring ~329 MB unpacked (`WebContent` 94 MB stripped, `Hub` 26.8 MB, `Compositor` 24.3 MB, `ImageDecoder` 15.9 MB, `RequestServer` 14.2 MB, ICU data 34 MB, plus resources/fonts/locales). Four current bounds in `main` refuse a package of this shape:
1. **`apppkg/src/lib.rs` (`MIND-APP-MANIFEST 1`):** `FILES_MAX = 256` and `MANIFEST_MAX = 64 * 1024` (64 KiB; > 500 resource/locale/helper files exceed both `FILES_MAX` and 64 KiB at ~130 bytes per `file` line), and there is not yet a manifest field declaring which internal helper binaries the package's entry program may spawn (pairing with `KRN`'s package-scoped helper spawn).
2. **`libmind/src/zip.rs` (`Limits::default()`):** `entries: 256`, `entry: 64 << 20` (64 MiB — refuses `WebContent` at 94 MB) and `total: 256 << 20` (256 MiB — refuses 329 MB unpacked).
3. **Whole-archive buffering in `effector_gw` ([750-EFF-0008](750-EFF-0008-application-packages.md)):** `package-begin` currently refuses any deployment archive over `8 MiB` because the gateway reads `.incoming.zip` whole into its `16 MiB` heap.
4. **Volume capacity:** the FAT16 boot volume is `504 MiB` in total (shared with boot slots A and B), so a ~330 MB package (plus keeping the previous version on update per `750-UPD-0019`) cannot fit on the 504 MiB boot FAT16 volume alongside two OS slots.

**Asked (for `UPD`, coordinating with `EFF`, `KRN` and `STO`):**
- Define the explicit contract revision (`MIND-APP-MANIFEST` version or bounds before 1.0 freezes, MC-12.4, MC-12.7) raising `FILES_MAX` (e.g. 4096) and `MANIFEST_MAX` (e.g. 512 KiB), raising `mind::zip::Limits` for large verified application packages (`entry` >= 256 MiB, `total` >= 512 MiB, `entries` >= 4096), and recording a package's allowed helper ELFs (`helper` lines or flags on `file` lines, describing and never self-granting per MC-3.11);
- Specify streaming archive verification/extraction (without reading a 330 MB ZIP whole into a 16 MiB heap) and where large application packages live (`storefs` / dedicated `data` partition rather than the 504 MiB FAT16 boot partition).
