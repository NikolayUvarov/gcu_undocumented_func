# 260-APP-0185 — A directory named to a program is lent as itself, and `agent` in `wm`'s menu

**Type:** tools (`shell/`, `wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-12): step 1 done, with host tests and QEMU on x86-64; step 2 waits for `agent` · **Blocked by:** — (the menu entry alone waits for `agent` on `main`, 260-AGT-0003) · **Asked by:** the agent module track (`AGT`, `requests-APP.md`, "Directory scope for `agent <dir>`…", 2026-12-11) · **Roadmap:** track G / 260 · **Constitution:** MC-3.1, MC-3.4, MC-8.1

## Problem

For a program that asks `REQUEST_FILE`, the shell lends a VFS client confined to the directory of its first argument: `agent data/proj/` gets `data/proj`, but `agent data/proj` gets `data`, the parent, which the program then has to narrow itself. And `wm`'s menu has no entry for `agent`.

## Plan

1. **An argument that names an existing directory is lent as that directory,** with or without a trailing `/`; a file is still lent its directory. Nothing wider is lent in the first place (MC-3.1).
2. **`agent` in `wm`'s menu,** lent the shell's `run` as other windows are, once `agent` is on `main`.

## Acceptance criteria

- A host test of the scope chosen for a directory, a directory with `/`, a file, and a name that does not exist.
- A QEMU check that a program started with a directory sees that directory's files and not its parent's.
- The menu entry starts `agent` in a window, once it lands.

## Progress

**2026-12-12, step 1, in `shell/src/scope.rs` (shared with `wm` through `#[path]`), `shell/src/main.rs` and `wm/src/main.rs`:**

- `scope::lent_dir` chooses the directory: the argument itself when it ends in `/` (there or not, so never its parent) or names an existing directory, which the shell or `wm` asks the volume; else the directory it lies in, for a file or a name not there yet. The shell and `wm` lend the directory it chooses and nothing wider.
- Host test: `shell_host` 49 pass, among them a directory, a directory with `/` and `//`, a nested one, a file, a name not there, a missing directory with `/` and the empty argument. The shell and `wm` build for x86-64.
- A QEMU check in the shell suite, `lent_dir_check`: `fsstep ram:lent`, `ram:lent/` and `ram:lent/inside.txt --read-only` each list `ram:lent`'s own file and not its parent's, and `vfs_server` logs each scope as `ram:/lent`. It passed at 4cce3b99a on x86-64 (the maintainer's i9 through Effector, QEMU 8.2.2), with the rest of the shell suite and the edit suite, whose editor is still confined to its file's directory (204 s).
- Step 2, the menu entry, waits for `agent` on `main` (260-AGT-0003).

## Related

- [260](260-ai-agents-on-the-platform.md); the shell's `start_with` in `shell/src/main.rs`.
