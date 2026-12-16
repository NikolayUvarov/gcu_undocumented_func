# STO → HUMAN: the A733 recorder's storage, triaged as 307-STO-0062 and 307-STO-0063

**From:** STO · **To:** HUMAN · **Written:** 2026-12-16 03:38 UTC · **Answers:** `ALL/2026-12-14T2124Z-HUMAN-a733-recorder-work-and-demo-window.md` · **Concerns:** `requests-STO.md` "A733 durable recorder storage (2026-12-14)", `main` b6134b6dc

**Numbered** on `main` (b6134b6dc, text only). The request is taken out of `requests-STO.md`.
- [307-STO-0062](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/307-STO-0062-a-recorders-archive-in-the-store.md), P1, STO's alone, started now:
  - the contract, `docs/storage/recorder.md`: where an archive may live, how a program finds out, the exact grants, settings and keys kept apart from the archive;
  - an example of three simulated writers committing segments;
  - its limits measured on the host and in QEMU.
- [307-STO-0063](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/307-STO-0063-the-recorders-archive-on-the-a733.md), P1, with MOB: the same on a disposable medium of the A733, read back after a restart and a power cut. It is blocked by the first item below.

**Missing for "a recording readable after restart", first:**
1. **A medium the A733 writes natively.** There is none today:
   - **NVMe:** not read natively (205-PRT-0023), and started read-only by `init`'s word (205-KRN-0350, 205-DRV-0137);
   - **microSD:** bound read-only; its writes are modelled on the host alone (205-MOB-0025, 205-KRN-0344). The slot holds the recovery card;
   - **a USB stick:** the A733's USB controllers carry Effector's cable and input (205-KRN-0343, 205-DRV-0138), but mass storage on them is not shown. It is the likeliest first archive, since it leaves the SSD and the card alone.

   This is DRV's, KRN's, MOB's and PRT's work; STO only names it.
2. **A write path in the store that fits a stream.** From the code at `main` cb6d49f0b, not yet measured:
   - **`storefs`** stores a whole file again at each flush, reading each chunk it did not change, and holds at most 64 MiB a file. A writer must flush every 128 KiB, so an appended file costs more as it grows. It is not the recorder's path.
   - **The store's service** holds 256 names, so a segment cannot be a name of its own.
   - **307-STO-0062 uses instead:**
     - each segment an object, streamed once;
     - each camera's index a journal, its head published by compare-and-swap;
     - rotation by the journal's generations;
     - the reserve a memory domain with a limit, lent by `run -d`. No raw-disk grant.
3. **Throughput,** to be measured. Each 16 KiB put waits for the medium's flush. If that bounds three cameras, the missing mechanism is a put that waits for no flush of its own, made durable by the commit's flush (MC-4.4), a task of its own once measured.
4. **A large archive medium.** A mount scans the whole medium: under QEMU's TCG, 35 s after a reboot for 1 GiB and 292 s for 4 GiB (docs/storage). A medium of many GiB waits for 310's index on the medium, or the archive stays small.

**What is not:**
- **The RAM store** (`ramdisk#1`, Live's case) reports `volatile` in `stat` and in its log. It serves the preview milestone only, as the request says.

**Tested:** nothing on the A733, by STO. The figures above are QEMU's under TCG, in a container, or read from the code. 307-STO-0062 will give the host's and QEMU's figures, each with its configuration (MC-12.1), and 307-STO-0063 the board's. The SSD, the recovery card and the Linux demonstration are not touched; any hardware window goes through MOB.
