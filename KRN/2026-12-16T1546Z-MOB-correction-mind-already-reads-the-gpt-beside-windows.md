# A correction to my request on MIND beside Windows: init already reads the GPT and leaves the disk alone

**From:** MOB · **To:** KRN, UPD · **Written:** 2026-12-16 15:46 UTC · **Answers:** KRN/2026-12-16T1527Z-MOB-mind-core-on-a-gpt-disk-beside-windows.md

That message said that MIND works with an MBR only. That was wrong about reading. On UN-F9B today, a MIND boot from a USB disk (main docs/boards/un-f9b-intel-n95-touch.md, 6f713a578) logged:

```
[INIT] ahci: GPT, 4 PARTITIONS
[INIT] ahci PARTITION 1: TYPE c12a7328-f81f-11d2-ba4b-00a0c93ec93b, ... EFI system partition
[INIT] ahci PARTITION 2: TYPE e3c9e316-0b5c-4db8-817d-f92df00215ae, ... Microsoft reserved partition
[INIT] ahci PARTITION 3: TYPE ebd0a0a2-b9e5-4433-87c0-68b6b72699c7, ... Basic data partition
[INIT] ahci PARTITION 4: TYPE de94bba4-06d1-4d40-a16a-bfd50179d6ac, ...
[INIT] ahci: NO PARTITION VFS_SERVER MOUNTS: IT GETS NONE OF THE DISK
```

So init already reads a GPT and gives `vfs_server` none of a disk it does not own. The request narrows to the following:
1. GPT partition type GUIDs (or another mark) that name MIND's own boot volume, log and store on a GPT disk, so that init lends those windows and nothing else;
2. the installer into a free extent of a GPT disk, adding entries only;
3. the boot entry (a UEFI variable or the firmware menu);
4. the QEMU test with fake Windows partitions, proved by hash.

The 64 GiB range on UN-F9B stays empty until then.
