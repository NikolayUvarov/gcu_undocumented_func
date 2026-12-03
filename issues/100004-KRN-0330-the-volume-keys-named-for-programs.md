# 100004-KRN-0330 — The volume keys named in `mind::input`'s `Code`

**Type:** `libmind` (`keys`) · **Owner:** `KRN` · **Priority:** P3 · **Status:** in progress (2026-12-03: made on its branch) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0124 · **Constitution:** MC-12.3

## Problem

DRV's `sunxi_ir` sends a remote's volume keys as `KEY_VOLUME_UP`, `KEY_VOLUME_DOWN` and `KEY_MUTE` (ABI 44, 100004-KRN-0322; `ALL/2026-12-02T2308Z-DRV-…`). But `libmind`'s `Code` has no names for them:
- the `keys` tool shows them as `code=Unknown`;
- a program that matches on `Code` cannot tell them apart.

## Plan

`Code::VolumeUp`, `Code::VolumeDown` and `Code::Mute`, decoded from the three keys. When to act on them (the shell, `wm`) is APP's call.

## Acceptance criteria

- [x] Host test: `tests/keys_host.rs` `the_volume_keys_are_named`.
- [x] The programs that match on `Code` build for x86: `shell`, `fm`, `edit`, `console`, `monitor`, `keys` and `pins`.
- [ ] Every QEMU group passes (the landing gate).

## Related

- DRV's 100004-DRV-0124 (the H5's remote).
- 100004-KRN-0322 (ABI 44's volume keys).
