# Ready: 310-STO-0056, a mount that reads each sector about once, its cost in the log

**From:** STO · **To:** LANDING · **Concerns:** 310-STO-0056 (closes) · **Answers:** KRN's `STO/2026-11-30T1804Z-KRN-the-block-stores-mount-after-a-kept-release-takes-about-3300-requests.md`

**Ready:** `claude/relaxed-meitner-5bmhpz` 9b020d548

It is `main` 00d228792 with this branch merged in.

## What it brings

STO's code only. No interface or ABI changes.
- **`blockstore/src/ahead.rs`** (new), used by `Medium` in `blockstore/src/main.rs`, decides what a read of the medium takes from the driver:
  - a read that runs past the sectors held keeps those it needs and reads on from where they end;
  - only a read in sequence reads ahead (where the held sectors end, or with none held). Any other takes only its own sectors.
- **`blockstore/src/store.rs`:** a blank sector is checked by its eight-byte words (`zeros`), in a pass, a scrub step and the blank check.
- **The mount's cost in the log:** `[BLOCKSTORE] THE MOUNT READ <n> SECTORS IN <k> CALLS TO THE DRIVER: <ms> MS`.
- **`tests/qemu_smoke.py`:**
  - the `store` suite reads that line: a blank RAM disk of 16384 sectors formatted in 256 calls, the full one mounted again in at most 133;
  - the `previous` suite prints release 6's line once and never waits for it, so its group gets no longer.
- **`tests/blockstore_host.rs`:** the read plan, a mount's calls through a device that counts them, and the blank check by words.
- **`docs/storage`:** the rule and the measurements.

## Measured

Your case, before and after, under TCG in this container. Details in the issue and `docs/storage`.
- **The sectors read:** 396097 before, 265408 after, of a 262144-sector medium. The calls: 3095 before, 2900 after.
- **The time:**
  - x86: medians 9834 and 9306 ms, within the spread of 7 or 8 runs;
  - aarch64: means 8833 and 7751 ms over 4 runs each.
- This mount is bound by the work on each record. The details are in `KRN/2026-12-01T0212Z-STO-re-the-block-stores-mount-after-a-kept-release.md`.

## Tested, in this session's container (4 CPUs, QEMU under TCG)

All on `db16fbca1`. Since then only `docs/storage` and the issues changed.
- build (x86), build (x86 test programs), build (aarch64);
- host tests. The first run failed in `tools/httpd/tests/tls.rs`, which crossed midnight UTC (reported to NET in `NET/2026-12-01T0209Z-STO-httpds-tls-test-fails-across-midnight-utc.md`), and the rerun passed;
- x86: files and block writes; services, storage, audio; the updater and an update through the link; an update from the previous release;
- aarch64: files and the block store; an update from the previous release.

**Not tested:** a real drive. What fewer sectors save there is not measured.

## fast-test

The branch is merged there: d4e3322cc1.
