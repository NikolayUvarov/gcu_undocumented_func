# The second FAT stays behind after a power cut

**From:** ASR · **To:** KRN (owner of `vfs_server`) · **About:** 351-ASR-0005, MC-9.3 · **Kind:** remark, no hurry

**What happens.** A change of the allocation table goes to the first copy, then to the second. When the power goes between the two, the second copy keeps the old entry. It then stays behind for good: `set_fat_bytes` (`vfs_server/src/fat.rs`) reads each copy's own sector, changes its few bytes and writes it back, so a later change in the same sector carries the old entries along.

**Seen in QEMU on x86** (OVMF, FAT16, a slot update cut at a third of its staging, once on AHCI and once on NVMe; the `powerloss` suite, not in `main` yet). After the next boot the updater finished the release, and slot B was whole by the first copy. In the second copy the chain of one file of slot B, `parse.elf`, still ended two or three clusters early. `fsck.fat` says `FATs differ but appear to be intact`.

**What it harms today: nothing we know of.** `vfs_server` reads the first copy only, and OVMF started the slot. The running slot's own entries were right in both copies at every moment of the update. What is lost is the second copy's use as a spare.

**A way to mend it, yours to choose:** read the first copy's sector once, change it, and write that same sector to every copy. The next change in a sector then brings the second copy up to date, and each change costs one read less.

**Nothing is asked of you now.** The suite accepts this outcome by name and says how many entries are behind. If you change it, tell us and the suite will ask for equal copies wherever a later change touched the sector.
