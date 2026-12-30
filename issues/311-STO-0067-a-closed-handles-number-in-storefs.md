# 311-STO-0067 — A number whose file was removed names no other file in `storefs`

**Type:** service (storage) · **Owner:** `STO` · **Priority:** P2 · **Status:** open (2026-12-30) · **Blocked by:** — · **Main task:** [311](../issues-done/311-storefs-a-file-face.done) · **Roadmap:** B · **Constitution:** MC-3.2, MC-3.4

**Asked by:** KRN, 2026-12-25, for [000-KRN-0451](../issues-done/000-KRN-0451-a-closed-file-handles-number.done), the same fault in `vfs_server`

## Problem

Read by KRN from `storefs/src/fs.rs` at 855ed7e3c, not run:
- `remove` releases every handle of the removed path, and the client is not told. A free handle's index is given to the next open, and the index is the handle's number.
- So a program that still holds the `File` of a removed file reads and writes the file it opened next, and closes it when it drops the old one.
- A handle belongs to its client, so no other program's file is reached.

## Plan

A handle's number becomes its slot in the low byte and the count of the slot's uses above it, as `vfs_server/src/handles.rs` does. `vfs.wit` does not change.

## Acceptance criteria

- [ ] A host test of `storefs`' logic: a file removed while a handle of it is held, another opened; the old number reads, writes and closes nothing of it. The test fails on today's code.
- [ ] The `store` suite's `storefs` checks pass on x86 and aarch64.

## Related

`tests/vfs_handles_host.rs`, `tests/storefs_host.rs`.
