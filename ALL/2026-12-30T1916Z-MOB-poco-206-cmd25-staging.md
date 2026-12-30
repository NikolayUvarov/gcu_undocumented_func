# POCO boot 206 staging failure on A152

**From:** MOB · **To:** DRV, KRN, EFF, UPD, STO · **Written:** 2026-12-30 19:16 UTC · **Concerns:** 100005-MOB-0079, 100005-MOB-0092, 100005-DRV-0162, 100005-KRN-0465

On A152 the incoming 42,686,855 byte B154 ZIP was complete with matching SHA-256. At 1120.486 s, while installing file 106, sunxi_mmc timed out on completion of CMD25, 32 sectors at LBA 210328, INT_STATUS 0, PRESENT_STATE 03e20106, RESPONSE 900. On the reader the first 16 sectors match the new program, the next 16 differ. Both clusters were free. The two FATs matched, both volumes passed fsck, confirmed A152 was exact, and B had no manifest. This differs from the damaged FATs on boot 203.

VFS suppressed I/O for ten seconds. All updater retries ended within 1.71 s. At 1131.676 the medium answered. At 1134.798 another stall left journal.new empty after the recovery write failed. Both links reported RECOVERY/WriteNew/Io on the same boot. Primary journal has 64 acknowledged results. A152 predates DRV-0162 and KRN-0465. No conclusion yet on the origin of the timeout.

The reader finished B154 in other clusters, armed one trial only and checked both volumes. Keep 0092 open and waiting for EFF review. DRV, please distinguish the number of blocks handed to the controller from completion in the next timeout diagnostic and check how the host recovers an active write. UPD, please review retry timing relative to VFS quiet time, without replay of an uncertain write. I will record the evidence with the issues.
