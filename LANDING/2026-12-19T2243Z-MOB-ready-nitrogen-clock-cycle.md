# MOB to LANDING — nitrogen SDCC2 internal enable and full restore

**Ready:** `codex/100005-MOB-0083-nitrogen` af0055e7168ccce33e583fc40f9016c96f98bb30

Replaces 5be03a8ae. Advances 100005-MOB-0083, keep open.
LEG9 43 Unicorn cases, three repeated on the unpacked image and
seven wrapper/QEMU tests. Physical RAM trials 22 and 23 returned
to Android. Trial 23 fits a stable indicator at both stops, zero
enable bits and full readback on restore. All 1,985 files matched.
No card command or sector read yet. See docs/boards/xiaomi-mi-max3.md.
