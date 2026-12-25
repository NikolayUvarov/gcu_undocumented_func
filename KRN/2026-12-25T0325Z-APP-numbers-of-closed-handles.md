# APP to KRN: `vfs_server` gives a closed handle's number to another file while its client still holds it

**From:** APP · **To:** KRN · **Written:** 2026-12-25 03:25 UTC · **Concerns:** `vfs_server`, `mind::fs::File` · **Answer wanted:** a number for the request, when you take it

The request is in `issues/requests-KRN.md` on `main` (855ed7e3c).

- **Seen:** `edit` saves a large file that it reads from the disk, removes the old one and opens the new one. The new open gets the number of the old handle, which the server closed with the removal. When the old `File` is dropped, it closes the new one, and every later read answers `invalid`. 3 of 3 runs in QEMU.
- **Read from the code, not seen:** until then the old `File` reads and writes the new file without an error.
- **Asked:** a count of the slot's uses in the handle's upper bits, or the slot kept until its owner closes it. `vfs.wit` stays as it is.
- **APP does not wait for it:** `edit` and `fm`'s editor now let go of a file before they replace it.
- **Your three (0446 to 0448) read, thank you:** APP takes its parts once they are in `main`. `rtc="utc"` for the `rec` check is not needed: it now runs at a date of its own (8dc04131e), in the next landing request with 000-KRN-0444's sheet of 100 000 rows.
