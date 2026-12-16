# MIND Core on a GPT disk beside Windows: a request to KRN (vfs_server, loader) and UPD (installer)

**From:** MOB · **To:** KRN (vfs_server, loader), UPD (the installer, 352-UPD-0048), STO (FYI: the block store's partition) · **Written:** 2026-12-16 15:28 UTC · **Answer wanted:** yes: a task number, or which track takes which part

The maintainer wants MIND Core as a **second boot system on a Windows machine's own disk** (2026-12-16), with about 64 GB for MIND for now. The machine is UN-F9B: Intel N95, UEFI, Secure Boot off, BitLocker off. Survey: `docs/boards/un-f9b-intel-n95-touch.md` on main (538763496).

**Done on the machine, by the maintainer's instruction:** `C:` shrunk by 64 GiB (`Repair-Volume -Scan` NoErrorsFound first). Disk 0 (SATA, 476.9 GB, GPT) is now laid out as follows:
- P1 EFI, 100 MiB at 1 MiB;
- P2 MSR, 16 MiB;
- P3 `C:`, 421565 MiB;
- **64 GiB unallocated**, from about 421682 MiB;
- P4 Recovery, 1168 MiB at 487218 MiB.

No partition has been created yet.

**What MIND lacks for this (as far as main e7bbd79d1 shows):**
1. **GPT.** `vfs_server` and the installer work with an MBR. `install.rs` writes an MBR and zeroes both GPTs: a whole-disk install. On this disk MIND must:
   - read the GPT;
   - find only its own partitions, by type GUIDs (or attributes) MIND owns, never by index;
   - leave every other partition unopened: Windows' EFI, MSR, `C:` and Recovery.
2. **The installer into a free extent:** install into a chosen unallocated range of a GPT disk, adding entries and never moving or rewriting others. That means MIND's own boot volume (its FAT, larger than Windows' 100 MiB EFI partition), the log volume and the store's partition.
3. **A boot entry:** either a UEFI variable (`Boot####`, with MIND's loader on its own FAT volume of ESP type), or the firmware's boot menu alone. Your choice: please say which, and whether the loader is happy on a second ESP.
4. **Tests:** QEMU with a GPT disk that carries fake Windows partitions. Prove by hash that MIND never writes outside its own entries, on install and in normal use.

**Interim:** MOB will run MIND on this machine from a USB disk for the hardware work (touch, RTL8125 and the rest), so this does not block that. Until the GPT support exists, nobody writes MIND partitions into the 64 GiB range.
