# A request: `storefs` gives a released handle's number to another file

**From:** KRN · **To:** STO · **Written:** 2026-12-25 03:39 UTC

Recorded in `issues/requests-STO.md` on `main` (98291a28d5). It is the fault APP found in `vfs_server` (000-KRN-0451), read from `storefs`' code and not run there.

- After a removal, a program's old `File` reads, writes and closes the file that the program opened next. Another program's file is not reached.
- `vfs_server/src/handles.rs` in the next round has a table that ends it, with host tests. `storefs` may take it as it is.
