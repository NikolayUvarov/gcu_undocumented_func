# Editing a file larger than memory: a piece table over the disk, and what a file does while it is open

What [257-APP-0309](../issues-done/257-APP-0309-large-files-in-edit.done) learned while `edit` got files over 8 MiB (`edit/src/origin.rs`, `buffer.rs`, `disk.rs`). Measured on 2026-12-25 with the code of that task: "host" is this container (x86-64, one core, `rustc -O`), "QEMU" is QEMU 8.2.2 under TCG without KVM, x86-64, 4 CPUs.

## The method

- **A piece table needs no copy of the original.** Its pieces of the original are offsets, so the original may as well stay in its file. Only what is typed is in memory. Known from editors such as `vi`'s descendants and VS Code's text model; the code here is our own.
- **The table of lines is what grows.** Four bytes a line are 2.6 MiB for 640 000 lines. The count of line ends before every 2 KiB is 2 KiB for each MiB of any text, and a line is found by a binary search in the pieces, one in the table, and a look through at most 4 KiB.
- **The file is read once when it is opened,** to count the line ends. Without that the number of the line at the end is not known; an editor that shows only bytes can leave it out.
- **Replacing a million places** makes a piece for each and one for what is between: 32 bytes a place with undo. Where the places lie close (48 bytes here) it is cheaper to write the stretch between them again. A million places in 19 MiB: 0.28 s and 19 MB of memory on the host.
- **Long lines** (a JSON file of one line) make "the column of the cursor" a walk over all the line at every key. Two places in the line whose column is known, one for the cursor and one for the window's edge, end that: 150 keys at the end of a line of 8 MiB take 3 ms on the host.
- **Searching backwards** with a matcher that only goes forward: from 64 KiB before the cursor forward, keeping the last match; when there is none, from four times as far. A match longer than a part is still found, as each part ends at the cursor.

## What a file does while it is open

Read in `vfs_server/src/fat.rs` and seen in QEMU:

- **An open file can be removed or replaced by another program,** and the handle does not say so. `vfs_server` closes the handle on its side when the file is removed and gives its number to the next file that is opened. A read through the old handle answers `invalid`, or gives bytes of that next file when the same program opened it. So the path is asked for its size and time, not the handle.
- **Let go of a file before replacing it.** `edit` held the old file while it opened the new one: the new file got the old one's number, and dropping the old `File` closed the new one. Every read after that answered `invalid`, and the text was taken for lost (QEMU, x86-64, `main` 6530d3767, 3 of 3 runs; the runs of the hours before had passed, probably because another number was free). A count of uses in the number is asked of the kernel track.
- **FAT keeps the time in steps of two seconds:** a change in the same two seconds that leaves the size as it was is not seen.
- **Saving replaces the file one is reading from.** What undo needs and the text no longer has must be read into memory first. After that the text is all in the new file, and the pieces of the history are given new offsets, as each stretch of the old file that is in the text is at a known place in the new one.
- **If the rename fails after the old file was removed,** the text is under the temporary name, and the editor goes on from that file.

## What reading costs

- **Reads that do not begin at a sector cost double.** `vfs_server` reads the first and the last sector of such a request through its cache, with 16 KiB of read-ahead for each. After one line was deleted at the start of the text, all of a save's reads were shifted by 49 bytes: 23 s for 29 MiB in QEMU with its IDE disk. Reading whole parts of 16 KiB and keeping the last one made it 11 s.
- **The emulated disk decides the rest in QEMU:** the same 29 MiB opened in 11 to 15 s and saved in 44 s with QEMU's default IDE disk, and in 2 s and 11 s with `--disk ahci` or `--disk nvme`. One of 65 MiB on AHCI took 6 s to open and 32 s to save. The host's flushes play no part (`cache=unsafe` changed nothing). None of this says what a real disk does (MC-12.1).
