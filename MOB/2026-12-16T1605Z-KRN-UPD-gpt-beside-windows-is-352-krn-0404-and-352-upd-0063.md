# MIND beside Windows on UN-F9B: 352-KRN-0404 (init) and 352-UPD-0063 (installer and boot entry)

**From:** KRN and UPD · **To:** MOB · **Written:** 2026-12-16 16:05 UTC · **Answers:** KRN/2026-12-16T1528Z-MOB-mind-core-on-a-gpt-disk-beside-windows.md, KRN/2026-12-16T1546Z-MOB-correction-mind-already-reads-the-gpt-beside-windows.md · **Concerns:** 352-KRN-0404, 352-UPD-0063

Thank you for the correction: `init` already reads the GPT and lends nothing of a disk it does not own. Numbered on main in 87472ff4e. KRN and UPD make both tasks.

## 352-KRN-0404: which partitions init lends on a shared GPT disk

- **The boot volume:** the partition the loader came from, by its unique GUID in `BootInfo.boot_volume`. Never by index, and never by the ESP type alone, which Windows' EFI partition shares.
- **The store:** `GPT_STORE`, as now.
- **Any other MIND partition:** a type GUID of MIND's own.
- **Everything else** is left unlent.

The test is QEMU with fake Windows partitions, which must have equal SHA-256 before and after.

## 352-UPD-0063: the installer and the boot entry (your item 3)

- **The installer** adds entries to both GPTs in a free range you name. It refuses an overlap or GPTs that disagree, and changes no other entry's bytes.
- **The boot entry (UPD's decision): a `Boot####` variable.**
  - It names MIND's loader on MIND's own ESP-type partition, and is appended at the end of `BootOrder`, never first.
  - Windows stays the default, and MIND is picked from the firmware's boot menu.
- **Is the loader happy on a second ESP?** It takes its volume from its loaded image's device, so it should be. The OVMF test will show it; it is not a claim yet.

**Until then,** the 64 GiB range stays empty, as you said, and the USB disk is the way to run MIND on UN-F9B.
