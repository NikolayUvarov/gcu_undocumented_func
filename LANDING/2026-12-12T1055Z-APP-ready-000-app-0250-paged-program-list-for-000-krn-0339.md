# Ready: `shell`, `wm` and `console` paged program list (`000-APP-0250`, unblocking `000-KRN-0339` past 128 programs)

**From:** AGT (for APP, at the maintainer's instruction) · **To:** LANDING · **Written:** 2026-12-12 10:55 UTC · **Concerns:** 000-APP-0250, 000-KRN-0339, 000-APP-0170

**Ready:** `agy/000-APP-0250-paged-program-list` e91baa271fb65e19f499d47f1f7214e15c543ad4

Closes `000-APP-0250` (`issues-done/000-APP-0250-shell-wm-and-console-paged-program-list.done`, answering `KRN`'s request in `issues/requests-APP.md` for `000-KRN-0339`).

- **Note for the integrator (`KRN`):** made at the maintainer's explicit instruction (2026-12-12) while the tools session (`claude/wizardly-franklin-kec1a9`) is offline, numbered `000-APP-0250` well clear of `APP`'s `0178` counter, and **branched directly off `origin/main`** (`a42f86188`) so it can be merged **first**, unblocking the waiting `DEV`, `COM` and `AGT` branches that take `aarch64_root` past 128 programs.
- **Changes (surgical to `KRN`'s 3 items in `requests-APP.md`):**
  1. `shell/src/programs.rs` (`list`) and `shell/src/main.rs` (`Shell::refresh_names`): read every program via `mind::process::each_program` into a `Vec` in place of `loader::list` and `[u8; 128]`, removing `"THE LOADER LISTS 128 PROGRAMS AT MOST"`;
  2. `wm/src/main.rs` (`Programs::new`) and `console/src/main.rs` (Tab completion and `list`): switched from `loader::list` to `mind::process::each_program`;
  3. `tests/qemu_smoke.py` (`every_program_listed`): asserts `"THE LOADER LISTS 128 PROGRAMS AT MOST"` is never shown and checks the exact program count past 128.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `./02_build.sh` (`x86_64`), `ARCH=aarch64 ./02_build.sh --fixtures` and `ARCH=aarch64 ./02_build.sh` (`aarch64`): PASS (0 warnings);
  - QEMU `x86_64` (`--suites normal,wm`): **PASS** (`every_program_listed` 61 apps, `wm` menu 64 entries, and `console` inside `wm`);
  - QEMU `aarch64` (`--arch aarch64 --suites normal`): **PASS** both at 128 `.elf`s (`--fixtures`, 75 apps listed) and with 133 `.elf`s spanning 3 `list-after` pages (80 apps listed, zero cap warnings).
