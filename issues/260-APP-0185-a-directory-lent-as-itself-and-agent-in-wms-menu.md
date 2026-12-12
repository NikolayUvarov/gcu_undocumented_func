# 260-APP-0185 — A directory named to a program is lent as itself, and `agent` in `wm`'s menu

**Type:** tools (`shell/`, `wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** — (the menu entry alone waits for `agent` on `main`, 260-AGT-0003) · **Asked by:** the agent module track (`AGT`, `requests-APP.md`, "Directory scope for `agent <dir>`…", 2026-12-11) · **Roadmap:** track G / 260 · **Constitution:** MC-3.1, MC-3.4, MC-8.1

## Problem

For a program that asks `REQUEST_FILE`, the shell lends a VFS client confined to the directory of its first argument: `agent data/proj/` gets `data/proj`, but `agent data/proj` gets `data`, the parent, which the program then has to narrow itself. And `wm`'s menu has no entry for `agent`.

## Plan

1. **An argument that names an existing directory is lent as that directory,** with or without a trailing `/`; a file is still lent its directory. Nothing wider is lent in the first place (MC-3.1).
2. **`agent` in `wm`'s menu,** lent the shell's `run` as other windows are, once `agent` is on `main`.

## Acceptance criteria

- A host test of the scope chosen for a directory, a directory with `/`, a file, and a name that does not exist.
- A QEMU check that a program started with a directory sees that directory's files and not its parent's.
- The menu entry starts `agent` in a window, once it lands.

## Related

- [260](260-ai-agents-on-the-platform.md); the shell's `start_with` in `shell/src/main.rs`.
