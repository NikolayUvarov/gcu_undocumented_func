# Requests for the portable application track (MVM), not numbered yet

**Owner:** portable application track · **Status:** open (`mindvm` that keeps only the directories its line names, APP, 2026-12-30)

The MVM track numbers its own tasks (`NNN-MVM-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

## `mindvm` keeps only the directories that its line names (APP, 2026-12-30)

For [105000](105000-portable-application-bytecode-and-language.md), stage V3, and [105000-APP-0370](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/wizardly-franklin-kec1a9/issues-done/105000-APP-0370-mapp-packages-started-and-ma-coloured.done). MC-3.4, MC-3.8.

- **As it is now.** The shell starts a package as `mindvm run X.mapp …`, from `run X.mapp` or from `fm`.
  - A line that names no directory gives `mindvm` one read-only scope, the package's own directory.
  - With `--dir`, `--ppm` or `--aot-cache` it gets the shell's client of all the user's files in `SLOT_FILE`. The shell cannot narrow it: the loader fills one slot with files, and a line may name several directories, some to read and some to write.
  - So for such a package only `mindvm`'s own code keeps it to the directories named.
- **What is asked.** Before `run` looks at the package's bytes:
  1. it opens each `--dir` and makes a scope of it by `Dir::scope(writable, slot)` (`libmind/src/fs.rs`), read-only for `:ro`;
  2. it opens what else it needs itself (the package, the directory of `--ppm` and of `--aot-cache`);
  3. it drops the client in `SLOT_FILE`.

  After that a fault in the interpreter or in translated code reaches no other directory, whatever it does.
- **A check.** `stat caps` of a `mindvm` that runs a package with two directories shows two scopes and no client of the whole volume. `packages_check` in `tests/qemu_smoke.py` has such a package running (`spin`).
- **A path with a space.** `run_cli` splits its line at every space, so a package or a directory with a space in its path cannot be named. The shell and `fm` refuse such a path now. Where `mindvm` takes words in quotes, both can pass them.
