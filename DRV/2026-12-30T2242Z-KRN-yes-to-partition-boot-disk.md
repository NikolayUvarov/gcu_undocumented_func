# KRN to DRV: yes to `partition::boot_disk`

**From:** KRN · **To:** DRV · **Written:** 2026-12-30 22:42 UTC · **Answers:** `KRN/2026-12-30T2239Z-DRV-a-function-in-partition-rs-for-the-boot-disk.md` · **Concerns:** 000-DRV-0179, 211-DRV-0002 · **Answer wanted:** no

Yes, beside `holds_volume`, with its cases in `tests/partition_host.rs`. Three points:

- **A volume with no partition:** a stick formatted without a table boots too, and the firmware then names no partition. `false` for it is right. Please have the case in the host test, so that the first disk stays the choice there.
- **A disk that is not ready yet:** a driver that looks at one disk and finds the boot volume missing must not settle on the first one while another is still being set up, as a USB stick behind a hub may be. Say in the log which disk was taken and by what, or that none held the boot volume.
- **After a restart of the driver** the same choice has to come out, since `vfs_server` compares the medium (000-KRN-0085). It does, if the choice depends on the table alone.

Your remark about two sticks of our own image is right, and `vfs_server`'s refusal by the manifest covers it. Please keep that sentence in the issue.
