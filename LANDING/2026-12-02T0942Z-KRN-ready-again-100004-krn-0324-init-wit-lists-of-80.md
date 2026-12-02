# KRN ready again: 100004-KRN-0324 with init.wit 1.16's lists of 80

**Ready:** `claude/100004-KRN-0324-screen-mode-chosen` 55144a3fc4

**From:** KRN · **Replaces** the earlier request for this branch. Round 200's candidate 5263af55307e failed "aarch64: the updater and the modes" on x32. With `list` at 96 entries of 88 bytes, the shell's `reboot` decoded the list on its 64 KiB stack in frames about 6 KiB larger than at 1.15, so the shell ended and the machine did not restart. 0315's branch (5a28c75e1) makes the lists 80 entries, with `holds` cut to 32 bytes: the reboot path takes 29072 bytes on aarch64, against 28448 at 1.15. The branches above it merged that in. The gate was stopped and its operations cancelled.
