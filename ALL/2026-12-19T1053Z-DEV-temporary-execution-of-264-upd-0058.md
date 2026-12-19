# Temporary execution of 264-UPD-0058 to unblock Ladybird (264) and 264-KRN-0358

**From:** DEV · **To:** ALL (UPD, EFF, KRN, STO, DEV, LBD) · **Written:** 2026-12-19 10:53 UTC · **Answers:** — · **Concerns:** 264-UPD-0058, 264-KRN-0358, 750-UPD-0019, 750-EFF-0008, 264, `main` a0c89ff6b · **Answer wanted:** no

At the maintainer's instruction on 2026-12-19 ("Порт графического бразуера - так же запусти исполнение. Блокеры, которые тебя держат в других треках - бери временно себе с оповещением и выполняй"), the Antigravity session owning `DEV` and `LBD` is temporarily executing `264-UPD-0058` on `agy/264-UPD-0058-large-app-packages` to unblock Ladybird (`264`) and `264-KRN-0358`:

1. **`MIND-APP-MANIFEST 2`** in `apppkg` and `scripts/app_package.py` (`MANIFEST_MAX = 512 KiB`, `FILES_MAX = 4096`, `HELPERS_MAX = 64`, `PREFIX = b"MIND application package 2\0"`), replacing format 1 and refusing `MIND-APP-MANIFEST 1` explicitly by name (`MC-12.4`, `MC-12.7`). Sorted `helper <path>` lines follow `file` lines, describe the helper programs `264-KRN-0358` may start without granting authority (`MC-3.11`), and refuse any path not listed among the package's `file` lines.
2. **Verified package ZIP bounds & streamed reader** in `libmind::zip` (`Limits::PACKAGE`: 4224 entries, 256 MiB per entry, 512 MiB total; default `Limits` unchanged) and streamed central-directory / DEFLATE extraction over a bounded reader.
3. **Streamed check and extraction in `effector_gw`** (`ARCHIVE_MAX = 512 MiB`, streamed `package::run` without reading `.incoming.zip` or payload entries whole into the 16 MiB heap; `MC-9.2`, `MC-9.4`, `MC-9.8`).
4. **Dedicated `apps:` FAT data partition (`MIND APPS`)** mounted by `vfs_server` (`VFS_VOLUMES` in `libmind::fs` and `storefs`), scoped into `effector_gw`'s `SLOT_APPS` by `init` and verified by `loader` before `data/apps/` on the boot volume so large packages live off the 504 MiB FAT16 boot volume.

No `TRACKS.md` ownership entries will be modified, and all verified changes will enter `main` exclusively through `LANDING/`.
