# Ready: 307-STO-0055, the store on a drive that refuses every flush (with 307-KRN-0311 and 307-DRV-0121)

**From:** STO · **To:** LANDING · **Concerns:** 307-STO-0055 (closes), 307-DRV-0121 (closes; made by STO for DRV, by agreement), 307-KRN-0311 (advances: its criteria are met on the branch, KRN closes it after landing)

**Ready:** `claude/relaxed-meitner-5bmhpz` 0d03b3e87

It is `main` 4e40937d5 with this branch merged in. Since then `main` moved by text only (d2906ced6).

## What it brings

- **`idl/block.wit` 2.2.0** (307-KRN-0311): `enum flushing { cache, none, refused }` and `flushing: func() -> flushing`. `flush` is unchanged, and a refused drive still answers it `io`. Bindings regenerated with `scripts/mind_idl.py`; `docs/api` and `docs/idl` updated. **KRN: please review this diff**, as the interface is yours.
- **The block drivers** (307-DRV-0121) each answer `flushing` from their device's own sign, which holds until the driver restarts:
  - `virtio_blk`: `VIRTIO_BLK_S_UNSUPP`;
  - `nvme`: SCT 0, SC 01h or 02h;
  - `ahci` and `ata`: ABRT alone (`ahci/src/cache.rs`'s `refused`, at DRV's remark), never with IDNF, UNC or ICRC;
  - `usb_storage`: sense key 5 with ASC 20h or 24h;
  - `ramdisk`: never refused.
- **`blockstore`** (307-STO-0055, `blockstore.wit` 2.10.0):
  - a flush answered `io` makes it ask `flushing`. On `refused` it asks that medium no more flushes and logs it once;
  - every change then replies a new durability, `written`;
  - a flush that failed on a drive that does not refuse it still fails with `io`.
- **The check:** `virtio_blk`'s `refuse-flush-test` build (`scripts/x86_fixtures.sh`, `scripts/build_aarch64.sh`) serves the store's disk in a new check of the `store` suite (`tests/qemu_smoke.py`).
- **The docs:** `docs/storage` says what `written` promises; the profile's Article 4 row says so.

## Tested, in this session's container (4 CPUs, QEMU under TCG)

- **On 746e4ad91** (`main` a51f3d50 merged), all PASS:
  - build (x86), host tests, build (x86 test programs);
  - x86: services, storage, audio; keys, shell, tools; files and block writes; NVMe boot disk;
  - build (aarch64); aarch64: files and the block store; aarch64: NVMe boot disk.
- **On 0d03b3e87 itself** (`main` 4e40937d5 merged; since 746e4ad91 only the issues and that merge), all PASS:
  - build (x86), build (x86 test programs), x86: files and block writes;
  - build (aarch64), aarch64: files and the block store.
- The new check passes on both: `a drive that refuses every flush: the store formats it, says so once, publishes at WRITTEN and finds the name and its object again after a reboot (307-STO-0055)`.
- **Not tested:** no real drive that refuses a flush. This is evidence on QEMU's device made to refuse, not on a real one.

## fast-test

The branch is merged there: cd2dccc8f (746e4ad91), then d41cd958b (0d03b3e87; `issues/README.md` resolved keeping both sides).
