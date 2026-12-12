# 260-APP-0185 — A directory named to a program is lent as itself, and `agent` in `wm`'s menu

**Type:** tools (`shell/`, `wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-12): step 1 done, with host tests and QEMU on x86-64; step 2 written (`shell.wit` 1.14), its QEMU run to come · **Blocked by:** — · **Asked by:** the agent module track (`AGT`, `requests-APP.md`, "Directory scope for `agent <dir>`…", 2026-12-11) · **Roadmap:** track G / 260 · **Constitution:** MC-3.1, MC-3.4, MC-8.1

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

**2026-12-12, step 2, with `agent` on `main` since round 235:** `agent` was already listed under Other, since its request asks for a window; but a program `wm` starts gets none of the network, TLS, the parser, models or the block store, which `wm` does not hold, so `agent` started from there could reach no provider.

- `idl/shell.wit` 1.14 `start-program` (`libmind/src/idl/shell.rs` regenerated): for the window manager the shell started, the shell starts the program a line names in its window, opened if need be, as `run` typed there starts it, and lends it what it lends any program typed there. Only a program on the boot disk: a name that is empty, longer than 16 bytes, a path or a service's is `invalid`, so no shell command or script runs this way; `refused` for any other client; `busy` while a program runs in the front of that window.
- `wm`: a program that asks for the network (`REQUEST_NETWORK`, `REQUEST_TLS` or `REQUEST_SSH`) goes there from the menu and the Run line alike (`through_shell` in `wm/src/main.rs`), `console <program>` entries too. `wm` still starts `console`, its own terminal with what it holds, and the tests and benchmarks that run in it (`menu::starts_itself`), though `console` and `check` ask for the network. The status line says what the shell answered; a shell that refuses this `wm` leaves the start as before.
- The shell's `hub_window` and the new `program_window` share `in_window`.
- The wm suite's walk over every menu entry takes `[WM] THROUGH THE SHELL: …` as an entry's reaction: `Other>agent` must react so, and none of `console` and the tests may. `tests/wm_host.rs` checks which programs `wm` starts itself (68 pass).
- A QEMU check in the wm suite: the Run line's `agent` logs `[WM] THROUGH THE SHELL: agent: started in the shell's window` and the shell's note. `wm` starts no `agent` itself, and the shell's window shows `run agent` and `STARTED PID=… NAME=agent IN A WINDOW`: `agent` asks for a window, so the shell opens one of its own for it, which the check finds by that PID and closes. The check's first version looked for `agent`'s line in the shell's window and failed at 11134cf8 on x86-64 for that reason alone; the menu walk passed there, `Other>agent` through the shell. The shell and `wm` build for x86-64 and aarch64.
- At 11134cf8 on the maintainer's i9 through Effector (QEMU 8.2.2): the shell suite passed on aarch64, `lent_dir_check` among it; the hub suite on x86-64, its improve window through the shell's window as before.

## Related

- [260](260-ai-agents-on-the-platform.md); the shell's `start_with` in `shell/src/main.rs`.
