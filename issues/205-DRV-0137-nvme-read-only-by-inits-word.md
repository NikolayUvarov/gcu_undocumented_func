# 205-DRV-0137 — `nvme` read-only by init's word `read-only`, the first instance too, for the A733's one disk

**Type:** driver (`nvme`) · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-12: driver in main, ready for DRV closure) · **Blocked by:** — · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** H / 205 · **Constitution:** MC-1.5, MC-2.3, MC-12.1, MC-12.3

## Problem

This is MOB's request "Primary NVMe read-only bring-up" of 2026-12-11, for [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md) and [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md). KRN's side is [205-KRN-0350](205-KRN-0350-the-a733s-nvme-started-read-only.md).

- **One disk, two systems.** The Orange Pi 4 Pro (A733) has one NVMe disk. It holds the Ubuntu the board falls back to and MIND's reserved partition. The first native trial may only identify and read it.
- **No honest way to say so today.** `nvme`'s first instance (no argument, or `0`) sends every command the driver uses. Only another instance (`nvme#1`, told `1`) or an argument that names none is read-only (213-DRV-0060).
- **No pretending.** Calling the A733's disk instance 1, or giving it an invalid argument, would make it read-only by accident. Neither MOB nor KRN wants that.

## Plan

1. **The word.** init's argument may carry the word `read-only`, beside the instance's number or alone: `read-only` and `0 read-only` both mean the first instance, read-only. The instance and its tag (`[NVME]`) stay as they are; another spelling (`ro`, `READ-ONLY`) names no instance and is read-only as before, never the first writing.
2. **What is refused.** Under the word, the instance keeps `nvme#1`'s allow-list (`guard::allowed`):
   - the admin queue takes only Identify, Create I/O Completion and Submission Queue, and Set Features for the Number of Queues, unsaved;
   - the I/O queue takes Read alone.

   So these are never sent: Write, Write Zeroes, Write Uncorrectable, Dataset Management (TRIM), Copy, Zone Append and Zone Management Send; Flush; Format NVM, Sanitize, Namespace Management and Attachment; firmware download and commit; Security Send; and any Set Features but the number of queues, unsaved (the write cache's, or anything saved).
3. **Refused at both boundaries.**
   - **At the service:** `read_only()` is true, so `block::serve` answers a client's write and flush `rights`. That is `block.wit` 2.2's error for a write-protected medium, so the IDL is unchanged.
   - **Inside the driver:** its own `write` and `flush` are refused before the data buffer is touched.
   - **At the command:** `submit` refuses an opcode outside the list before the queue is touched.
   - **In the log:** each refusal names the mode, `READ-ONLY BY init's WORD`, within the existing bound of 64 lines, then every 1024th.
4. **One line at start:** `[NVME] READ-ONLY BY init's WORD: read-only (205-DRV-0137): ONLY IDENTIFY, THE I/O QUEUES' BRING-UP AND READS REACH ITS CONTROLLER; NO WRITE OR FLUSH`.
5. **Unchanged:** reads, Identify, the admin queue's setup, and everything without the word.

## What the instance still writes under the word

All of the following change the controller's state only, never the medium, so they are kept:

- **Registers:** CC cleared, which disables and resets the controller; AQA, ASQ and ACQ for the admin queue; CC set to enable it; the doorbells.
- **Set Features, Number of Queues (07h), SV clear:** a volatile count, the same as `nvme#1` sends. It is the one command whose order differs from the writing first instance, which creates its queues without asking.
- **Create I/O Completion and Submission Queue:** the queues lie in the driver's own DMA region, not on the disk.

The driver sets no Host Memory Buffer (Set Features 0Dh), and sends no Asynchronous Event Request, no Get Log Page, no shutdown notification (CC.SHN) and no saved feature. Get Features for the write cache is not asked under the word, so `flushing` reports a present cache as `cache`; no flush is sent in any case.

A read-only instance also reads and hashes the disk's first MiB at start (`SECTORS 0 TO 2047 READ: SHA-256 …`), as `nvme#1` does, so that the board's bench can compare it with Linux's.

## Acceptance criteria

- [x] Host cases (`tests/nvme_host.rs`):
  - `read-only` and `0 read-only` give the first instance with `Mode::Word`; another spelling gives no instance;
  - under the word, every write-class opcode named above is refused, and Read, Identify and the queues' bring-up go;
  - without the word, the first instance sends what it always sent;
  - a refusal names the mode.

  Each case is checked against a hand-broken `guard.rs`.
- [x] QEMU, x86, in the `nvme2` suite: the first instance under the word, on a GPT disk of another system, with nvme's test build `read-only-word` standing in for init's argument.
  - It says the word and reads the disk (its first MiB's SHA-256 is the image's).
  - Its own write, flush and 12 write-class commands are refused naming the word, and none is sent.
  - The test's vfs_server finds it read-only, and its write and flush are refused at the service.
  - QEMU's trace shows only Identify, Set Features 07h unsaved, the queues' creation and Read; no write or flush.
  - The image file's SHA-256 is unchanged.
- [x] The existing NVMe and storage groups (x86 and aarch64) pass unchanged.
- [ ] Not this task's to show: the A733 starting `nvme` with the word is 205-KRN-0350's, and its own run is MOB's (MC-12.1). QEMU's controller is not the A733's disk, and tests are not proofs (MC-12.2).

## Progress

**2026-12-12:** implemented on `claude/205-DRV-0137-nvme-read-only` (f4a2f4d24, b533cd4ee; `main` 43cfa3f14 merged in at 4583d48e6). Round 228 landed c85ab1f30 in `main` (22a6170c8).

- **Host cases:** `tests/nvme_host.rs` has 12 cases, 5 of them new. Each was checked against 17 hand-broken versions of `guard.rs` (the word ignored or kept as an instance; Word writing; Flush, Write Zeroes, DSM, Copy, Format, Sanitize or Namespace Management let through; Set Features let through by its low byte or for the write cache; reads or the queues refused; the first not writing; Copy unnamed; the refusal naming the testing stage). Every break was caught.
- **Runs on LEG9** (WSL2, QEMU 8.2.2, 4 CPUs), `scripts/ci_local.sh` at 4583d48e6, all PASS:
  - build (x86), host tests, build (x86 test programs);
  - x86: services, storage, audio; x86: files and block writes; x86: NVMe boot disk (`vfs`, `nvme2` with the new check);
  - build (aarch64); aarch64: files and the block store; aarch64: NVMe boot disk.

  The logs are in `~/.local/share/mind-bench/logs-2026-12-11/drv0137/run2/`.
- **The QEMU check:**
  - **The trace:** 5 admin commands (Identify twice, Set Features 07h with SV clear, Create I/O CQ and SQ) and 20 reads, no write and no flush.
  - **Refusals named:** the probe's 14 refusals, and 4 from the test's vfs_server: a write past the window, the 8-sector write, the unsealed write and the flush. Each says `READ-ONLY BY init's WORD`.
  - **The image:** its file's SHA-256 was unchanged.
- **Why an MBR disk:** init gives `vfs_server` no window of a GPT disk it did not boot from (307-KRN-0229). The check uses an MBR disk with a FAT32 partition so that a write-badged client exists.
- **Handoff:** the landing condition is met. DRV can close the driver task. The init change and board run belong to 205-KRN-0350.

## Follow-up, 2026-12-16: partitions hashed, and the A733's first native read

On `claude/205-PRT-0023-a733-nvme-stop`, a read-only instance also hashes the first MiB of each GPT partition, at most four, using reads only. 9263f9543 rereads each entry's sector before using it.

On the Orange Pi 4 Pro, 205-KRN-0350's run had the word, Identify and reads alone. Sectors 0–2047 were equal to Linux's. Partition 1 was equal apart from Linux's mounted flag. Before 9263f9543 the other partitions were not hashed. Not yet on the board with the fix.

## Related

- MOB's request: `issues/requests-DRV.md`, "Primary NVMe read-only bring-up", now numbered here and taken out of that file.
- [205-KRN-0350](205-KRN-0350-the-a733s-nvme-started-read-only.md): init passes the word on the A733 unless `link.conf` chooses writes.
- [213-KRN-0282](213-KRN-0282-nvme-1-the-second-nvme-controller-read-only.md), 213-DRV-0060: `nvme#1` read-only, the allow-list this reuses.
- [213-DRV-0105](213-DRV-0105-the-ryzens-second-nvme-disk-writable.md): another instance made writable, a task of its own. A bounded writer for MIND's partition alone on the A733 is a later task too.
