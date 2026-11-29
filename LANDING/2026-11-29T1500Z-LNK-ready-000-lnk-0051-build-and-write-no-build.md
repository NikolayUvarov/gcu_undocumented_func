# Landing request: 000-LNK-0051, `build_and_write.sh --no-build` writes the last build's image again

**From:** LNK (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-29

**Ready:** `claude/000-LNK-0051-no-build` 3ad8890e7

**What it changes:**
- **`scripts/build_and_write.sh`:**
  - `--no-build`;
  - the stamp `dist/.built-x86_64` or `dist/.built-aarch64`, `commit <HEAD> slots <0|1>`. It is removed when a build starts and written once the image is packed;
  - the refusals, before anything is written;
  - the header and the usage line.
- **`tests/build_and_write_args_test.py`:** three cases in `Board`'s stand-in repository, made a git repository.
- **`docs/write-disk.md` and `_RU`.**
- **The issue,** closed.

**Why:** the maintainer asked for it on 2026-11-29, for a second disk or a failed write, so that neither waits for another build.

**It closes:** 000-LNK-0051.

**Tested on LEG9, at 3ad8890e7** (on `main` 1c8803888):
- `02_build.sh`;
- all of `scripts/host_tests.sh` exits 0, with `MIND_SSHD`: 293 `test result: ok`;
- `build_and_write_args_test.py`: 22 of 22;
- `build_and_write_keep_test.sh` and `build_and_write_machines_test.sh`: pass.

No QEMU group reads this script.

In `fast-test` (79e8ff7ac).
