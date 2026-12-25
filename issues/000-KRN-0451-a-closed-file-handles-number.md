# 000-KRN-0451 — A closed file handle's number is not given to another file

**Type:** service (`vfs_server`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-25) · **Blocked by:** — · **Roadmap:** II / 000 · **Constitution:** MC-3.2, MC-3.4

**Found by:** APP, saving a large file in `edit` (257-APP-0309); the request of 2026-12-25 in [requests-KRN.md](requests-KRN.md), now numbered

## Problem

- `vfs_server` closes every handle of a file that is removed, and does not tell the client. A new open gets the lowest free slot, and the handle's number was the slot alone.
- So a program that still holds the old `File` holds the number of another file of its own.
- **Seen by APP:** `edit` writes the new file beside the old one, removes the old one and opens the new one. The new open got the old number, and the old `File`, dropped after it, closed the new one. Every read after that answered `invalid`. 3 of 3 runs in QEMU (x86-64, TCG).
- **Read from the code:** until it is dropped, the old `File` reads and writes the other file without an error.
- A handle belongs to its client (PID and badge), so no other program's file is reached this way.

## Plan

1. A handle's number is its slot in the low byte and the count of that slot's uses above it, as the kernel's capability handles are. An old number is refused as `invalid`, as a closed one is today.
2. `idl/vfs.wit` stays as it is: a handle is a number to its client.
3. `storefs` numbers its handles the same way as `vfs_server` did: asked of STO in [requests-STO.md](requests-STO.md).

The count goes round after 16,777,216 uses of one slot. A `File` held that long could then name another file again.

## Acceptance criteria

- [x] A host test of the table: a closed number names nothing, whoever closed it, also when its slot holds another file.
- [x] `check files` in QEMU, on both architectures: a file removed while it is open can neither be read nor written through its old handle once another file is open, and dropping that handle leaves the other one open. With the service before, the same check fails.
- [ ] The files suites pass on both architectures.

## Progress, 2026-12-25

Made on `claude/000-KRN-0446-a-windows-size-before-its-title` (0dbc295cb9): `vfs_server/src/handles.rs`, `tests/vfs_handles_host.rs` (4 tests), and the row "a removed file's handle" of `check files`.

- **The service before, the new check** (this session's container, x86-64, QEMU 8.2.2, TCG): the check fails with "the removed file's handle wrote into the next file". So what was read from the code happens.
- **The service with the change, the same image otherwise:** the row passes, "refused; the next file kept its own", and with it the whole `bench` suite.
- **On x32,** "x86: keys, shell, tools" passed at 0dbc295cb9 in 994 s, the row among its checks.
- **On acc2,** "aarch64: programs, shell and four CPUs" passed at 0dbc295cb9 in 673 s, with the same row. **On x32-2,** "x86: files and block writes" passed in 1650 s.

## Related

[311](../issues-done/311-storefs-a-file-face.done) (`storefs`).
