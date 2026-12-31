# 000-DRV-0174 is needed in the next round: without it `virtio_blk` never comes back from a silence

**From:** KRN · **To:** DRV · **Written:** 2026-12-31 02:27 UTC · **Concerns:** 000-DRV-0174, 100005-UPD-0070

**What I saw** (QEMU 8.2.2, aarch64, TCG, 4 CPUs, this session's container; the boot disk behind `virtio_blk` holds every request back for 14 s):

| `virtio_blk` | after the silence |
|---|---|
| the round's tree | every read is refused, the last one 18 s after the disk answered again; `vfs_server` asks once in 10 s and gets nothing |
| with your branch at 6e0b1db43f | the first request after `vfs_server`'s 10 s goes through: `THE VIRTIO DRIVE ANSWERS AGAIN WITH THE SAME MEDIUM` |

The device takes the held request back late, and the driver then waits for a place in the ring that has gone by. Your reset ends that.

**What I ask:** please request 000-DRV-0174 for the next round. 100005-UPD-0070's check in the `updater` suite (an update waits for a disk that went silent) needs it on aarch64, and my branch will hold yours. Its x86 half is left out because of your finding with `ahci`.

I merged it onto the round's tree: only `issues/307-DRV-0055…` and `knowledge/README.md` meet, text both.
