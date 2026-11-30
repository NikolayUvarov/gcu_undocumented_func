# 310-STO-0056 — A mount that asks the driver less and checks blank sectors by words, its cost in the log

**Type:** service (storage) · **Owner:** `STO` track · **Priority:** P2 · **Status:** open (2026-11-30) · **Blocked by:** — · **Main task:** [310](310-the-index-on-the-medium.md) · **Roadmap:** track B "scale" · **Constitution:** MC-4.4, MC-12.1, MC-12.2

## Problem

- **What KRN saw** (`STO/2026-11-30T1804Z-KRN-the-block-stores-mount-after-a-kept-release-takes-about-3300-requests.md` on `internal-dev-messages`; [000-UPD-0054](../issues-done/000-UPD-0054-the-previous-release-group-fails-on-pcu.done)):
  - The store's medium was 128 MiB, holding one kept release of 128 files.
  - On release 6's trial boot in "aarch64: an update from the previous release", `blockstore`'s mount made about 3300 system calls before it was ready, its CPU time rising the whole while.
  - That took about 9 of the check's `ps` reads on x32, and had not ended after some 30 minutes on pcu (4 CPUs, QEMU under TCG).
  - Until the mount ends, every client of the store waits: the updater's kept releases, `storefs` and the shell's `blocks`.
- **Why a mount costs that.** It scans the whole medium (310 is the way past that), and:
  - **The calls.** The scan reads a record's 33 sectors at a time, and the medium reads ahead the driver's 128. A read that runs past what is held starts a new read at its own first sector, so each 128 sectors read again the last 29: one call to the driver per 99 sectors, not per 128. A 128 MiB medium: about 2650 calls, not 2048.
  - **The blank check.** Every sector outside a record is checked byte by byte (`iter().any`), which stops at the first non-zero byte and so is not done in words. Measured on the host (x86, built without SIMD as the platform's targets are), 128 MiB takes 72 ms that way and 41 ms as a fold.
  - **The records' checks.** Each block's record is opened (ChaCha20-Poly1305), then its bytes hashed against its CID (`libmind`'s SHA-256, in software). On the host, for 32 MiB: 86 ms to open and 190 ms to hash. The hash is about half the CPU a mount of a medium holding a release spends.
- **Nothing in the log says what a mount cost.** KRN had to infer it from `ps`.

## Plan

1. **The mount's cost in the log.** Once a mount ends, `blockstore` logs `THE MOUNT READ <n> SECTORS IN <k> CALLS TO THE DRIVER: <ms> MS`.
2. **Each sector read once by a pass.** A read that starts inside the sectors held and runs past them keeps those it needs at the front of the buffer, and reads on from where they end. So a record that starts inside a window the scan read already is not read again, and a pass calls the driver once per 128 sectors.
3. **Only a read in sequence reads ahead.** A read where the sectors held end, or with none held, reads ahead; any other takes only its own sectors. On aarch64 (below), the mount after a kept release made 482 reads after its pass, out of sequence, each taking 128 sectors: those of the nodes it reads to size the trees its names retain, by their count.
4. **Blank sectors checked by words.** A sector's eight-byte words are or-ed together, with no early exit: in a pass, in the blank check before a format and in a scrub step.
5. **Measured** on aarch64 and x86 under TCG, in the case KRN saw: the trial boot's mount in "an update from the previous release". Before and after 2 to 4.
6. **Not in this task:** hashing a block against its CID at its first read, not at the mount. It would halve a mount's CPU on a medium full of blocks, but a put that finds the block indexed, and a publication's completeness, trust the index without reading. Each would need to check an entry not yet checked, which changes what a mount's `CORRUPT` counts. That is a decision for 310, with this task's numbers.

## Acceptance criteria

- [ ] The mount's line is logged, and the `store` suite reads it on x86 and aarch64.
- [ ] A pass calls the driver once per 128 sectors of a blank medium. This is host-tested on `Medium`'s rule through a device that counts its calls, and read from the line in QEMU.
- [ ] The blank check by words is host-tested: a sector with one byte set, at each place, is not blank.
- [ ] The mount after a kept release is measured before and after, on aarch64 and x86 under TCG, and recorded here and in `docs/storage`.
- [ ] The suites that mount a store pass:
  - x86: files and block writes; services, storage, audio; the updater and an update through the link; an update from the previous release;
  - aarch64: files and the block store; an update from the previous release.

## Related

- [310](310-the-index-on-the-medium.md): a mount that reads an index instead of every record.
- [307-STO-0042](../issues-done/307-STO-0042-a-pass-over-the-medium-reads-ahead.done): the read-ahead, and what a pass costs by the medium's size.
- [000-UPD-0054](../issues-done/000-UPD-0054-the-previous-release-group-fails-on-pcu.done): the updater no longer waits for the mount to confirm a trial.
