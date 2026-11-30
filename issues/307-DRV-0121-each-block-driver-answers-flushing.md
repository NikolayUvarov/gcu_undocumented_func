# 307-DRV-0121 — Each block driver answers `flushing` (`block.wit` 2.2)

**Type:** drivers · **Owner:** `DRV`; made by `STO` on `claude/relaxed-meitner-5bmhpz`, at DRV's word of 2026-11-30 · **Priority:** P2 · **Status:** open (2026-11-30: numbered from `requests-DRV.md`; made, in test) · **Blocked by:** [307-KRN-0311](307-KRN-0311-block-wit-2-2-what-a-flush-is-on-a-drive.md) (`block.wit` 2.2, made on the same branch) · **Main task:** [307](307-the-stores-own-partition.md), for [307-STO-0055](307-STO-0055-the-store-on-a-drive-that-refuses-a-flush.md) · **Constitution:** MC-6.6, MC-12.3

## Problem

A drive that refuses every flush answers each one `io`, just as a flush that failed once does, so the store cannot tell the two apart (DRV's question of 2026-11-28, [307-DRV-0055](307-DRV-0055-what-a-flush-reaches-per-driver.md)). `block.wit` 2.2 adds `flushing`, and each driver must answer it from what its bus says.

STO asked on 2026-11-30 (`requests-DRV.md`) and offered to make it with the store's part. DRV agreed and numbered it on 2026-11-30 (`STO/…-DRV-re-flushing-yes-make-it-as-307-drv-0121` on `internal-dev-messages`).

## Plan

Each driver answers `refused` only on the answer that means "this command is not taken", never on a transport or medium error. It keeps `refused` until it restarts, and `flush` still answers `io` on such a drive.

| Driver | `refused` on | `none` when |
|---|---|---|
| `virtio_blk` | `VIRTIO_BLK_S_UNSUPP` (2) to `VIRTIO_BLK_T_FLUSH` | no `VIRTIO_BLK_F_FLUSH` |
| `nvme` | Flush completed with status code type 0, code 0x01 (invalid opcode) or 0x02 (invalid field) | the volatile write cache is off |
| `ahci`, `ata` | FLUSH CACHE (EXT) ended with ERR, and ABRT alone in the error register | no write cache, or it is off (IDENTIFY) |
| `usb_storage` | SYNCHRONIZE CACHE answered with sense key 5 (ILLEGAL REQUEST) and ASC 0x20 or 0x24 | the cache is known off |
| `ramdisk` | — | always |

- **ATA's ABRT** (DRV's remark): ABRT can also come with a failed write. So `ahci/src/cache.rs`'s `refused` takes ABRT alone. IDNF, UNC or ICRC with it make the flush one that failed, not one the drive does not take. The command is FLUSH CACHE itself, and the drive answered it (no deadline passed).
- **A test build:** `virtio_blk`'s feature `refuse-flush-test` answers every flush as a device that does not take it, sending none. It is for the store suite's check only. `scripts/x86_fixtures.sh` and `scripts/build_aarch64.sh --fixtures` build it.

## Acceptance criteria

- [ ] Each driver answers `flushing` as in the table.
- [ ] `tests/flush_host.rs`: ABRT alone is a refusal, and ABRT with IDNF, UNC or ICRC is not.
- [ ] The store suite's check through the refusing `virtio_blk` passes on x86 and aarch64 (307-STO-0055).
- [ ] Every suite that touches a block driver passes.

## Related

- [307-STO-0055](307-STO-0055-the-store-on-a-drive-that-refuses-a-flush.md): the reason.
- [307-DRV-0055](307-DRV-0055-what-a-flush-reaches-per-driver.md): what each driver's flush reaches.
- [307-KRN-0311](307-KRN-0311-block-wit-2-2-what-a-flush-is-on-a-drive.md): `block.wit` 2.2.
