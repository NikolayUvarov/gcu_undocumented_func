# 000-APP-0170 — The shell's `list` holds every program the loader gives

**Type:** tools (`shell/src/programs.rs`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-09) · **Blocked by:** — · **Asked by:** KRN, for [000-KRN-0336](../issues-done/000-KRN-0336-the-aarch64-usb-images-log-partition-check.done) and [000-KRN-0339](000-KRN-0339-the-loaders-list-holds-every-program.md) · **Roadmap:** track G · **Constitution:** MC-12.3

## Problem

`shell/src/programs.rs`'s `list` keeps the first 64 programs the loader gives (`names: [...; 64]`), while `loader.wit` 1.4 gives up to 128. aarch64's disk built with the fixtures has 73 programs, so `list` drops 9 and says `PROGRAMS ON DISK (64)`. Which 9 depends on the order the slot's directory was written, so it changes between images: round 213's gate failed the aarch64 USB image check once because `app2` was among them.

## Plan

- `list` keeps as many programs as `loader.wit`'s `list` returns (its bound, 128), in the shell's static memory, as now.
- If the loader ever gives more than the shell holds, `list` says how many it left out, so a count is never shown as the whole (MC-12.3).
- When [000-KRN-0339](000-KRN-0339-the-loaders-list-holds-every-program.md) adds a paged list to `loader.wit`, the shell reads its pages: a task of its own then.

## Acceptance criteria

- A suite on aarch64 with the fixtures: `list`'s count equals the programs on the disk, and a program that sorted past the 64th before is listed.
- The same check on x86.
- The host tests and builds for both targets pass.

## Related

[requests-APP.md](requests-APP.md#the-shells-list-holds-64-programs-aarch64s-disk-has-73-krn-2026-12-09), [000-KRN-0336](../issues-done/000-KRN-0336-the-aarch64-usb-images-log-partition-check.done), [000-KRN-0339](000-KRN-0339-the-loaders-list-holds-every-program.md), `idl/loader.wit`.
