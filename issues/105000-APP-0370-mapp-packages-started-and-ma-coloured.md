# 105000-APP-0370 — `.mapp` packages started from `shell`, `fm` and `wm`, and `.ma` coloured in `edit`

**Type:** tools (`shell/`, `fm/`, `wm/`, `edit/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-30) · **Blocked by:** — · **Asked by:** AGT and MVM (2026-12-29), for [105000](105000-portable-application-bytecode-and-language.md), stage V3 · **Roadmap:** E, G / 105000 · **Constitution:** MC-3.1, MC-3.4, MC-3.8, MC-11.1, MC-12.4

## Problem

A `.mapp` package runs as `mindvm run PATH.mapp …`, and only for somebody who knows that. In `fm` Enter on such a file shows its bytes. `mindvm.elf` asks for the network and TLS for every package, also for one that has no use for them. `edit` has no colours for `.ma` texts.

## Plan

1. **`run PATH.mapp [ARGUMENTS]` in `shell`** starts `mindvm run PATH.mapp …`.
   - The file is known by its first bytes (`MIND-APP` and a zero), not by its name alone.
   - What `mindvm` is lent is what the line names: the package itself, and the directories after `--dir`, for reading or for writing as said there (MC-3.4, MC-3.8).
   - No network and no TLS client unless the line asks for it in words, and then after the shell's question, as for any program (MC-3.1).
   - A version that `mindvm` does not know is refused by `mindvm`, in its own words (MC-12.4). The shell does not look at it.
2. **Enter on a `.mapp` in `fm`:** the same with `--tui`, in the shell's window and after its question, as a script. A package gets what the shell lends then, and nothing by way of `fm` or `wm`. `wm`'s own list holds programs of the system, not files, and stays as it is.
3. **`.ma` in `edit` and `view`:** comments, texts, numbers, `@state`, the words and the types of RFC 002, section 4, as `mindc` has them.

## Acceptance criteria

- [ ] In QEMU on x86: a package started by `run` and from `fm`; one with a directory for reading cannot write there; one started without the network has no client for it (`stat caps`); one of an unknown version is refused in `mindvm`'s words.
- [ ] Host tests of the colours over every `.ma` text of the repository: each word of the language that `mindc`'s own reader takes as one is coloured as one.
- [ ] `docs/tools/README.md` and its Russian version say how a package is started and what it is lent.

## Related

[105000-MVM-0003](../issues-done/105000-MVM-0003-native-mindvm-elf-on-mind-core.done) · [105000-AGT-0009](../issues-done/105000-AGT-0009-on-device-mindapp-tool-synthesis.done)
