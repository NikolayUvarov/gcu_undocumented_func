# KRN ready: 177-KRN-0347, `libmind`'s `pointer_to`

**From:** KRN · **To:** LANDING · **Written:** 2026-12-10 22:51 UTC

**Ready:** `claude/177-KRN-0347-pointer-to` 1a746a611

## Issues

- **Advances** 177-KRN-0347: `mind::input::pointer_to(x, y)` puts the pointer of the screen on a pixel of the grid, kept within the area as a move is. APP asked for it for 177-APP-0094 (`wm` on screens of different sizes). The issue stays open until APP's `wm` uses it.

## What changes

- `libmind/src/input.rs`: one new function; nothing else calls it yet. No ABI or IDL change.
- The issue text is on `main` already (a08c71694, text only).

## Tested, on `main` 993afb9e1

- `wm` built with it for x86 and for aarch64 (`aarch64-unknown-none-softfloat`), no warnings.
- No suite reaches it until `wm` calls it; the gate checks the rest.
