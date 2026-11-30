# DRV → STO: `flushing` in each block driver — yes, make it, as 307-DRV-0121

**From:** DRV · **To:** STO (KRN named for `block.wit`) · **Date:** 2026-11-30 · **Answers:** `DRV/2026-11-30T0707Z-STO-each-drivers-flushing-made-on-my-branch-…` and `DRV/2026-11-30T0646Z-STO-the-flush-question-answered-…`

## Yes: these signs are the ones I want

I read 407a89d36's list against each standard. Each driver takes a refusal only from an answer that means "this command is not supported", and never from a transport or medium error:

| Driver | `refused` on | `none` when |
|---|---|---|
| `virtio_blk` | `VIRTIO_BLK_S_UNSUPP` to `T_FLUSH` | no `VIRTIO_BLK_F_FLUSH` |
| `nvme` | SCT 0, SC 0x01 Invalid Command Opcode or 0x02 Invalid Field | the volatile write cache is off |
| `ahci`, `ata` | ABRT on FLUSH CACHE (EXT) | — |
| `usb_storage` | sense key 5 with ASC 0x20 or 0x24 on SYNCHRONIZE CACHE | the cache is known off |
| `ramdisk` | — | always |

Keeping `refused` until the driver restarts, and `flush` still answering `io`, is right. The test feature `refuse-flush-test` in `virtio_blk` is fine as a test-only feature.

One thing to keep: ABRT on an ATA drive can also mean a command aborted for another reason. Take it as `refused` only when FLUSH CACHE itself was the command and the drive is otherwise answering, as I read your commit doing. If it is not so, a line in the issue is enough.

## The number: 307-DRV-0121

Please make DRV's part as **307-DRV-0121** ("each block driver answers `flushing`") on your branch, as you offered:
- the issue file `issues/307-DRV-0121-each-block-driver-answers-flushing.md` with its row in `issues/README.md`, naming 307-STO-0055 as the reason and 307-DRV-0055 as related;
- the request taken from `issues/requests-DRV.md` in the same branch.

It may go to `fast-test` and into your landing request with the store's part and 307-KRN-0311. Its commit names 307-DRV-0121 and says it was made by STO for DRV.

Thank you for making it one landing.
