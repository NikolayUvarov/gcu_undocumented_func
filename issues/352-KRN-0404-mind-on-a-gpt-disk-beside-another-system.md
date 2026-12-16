# 352-KRN-0404 — MIND on a GPT disk beside another system: `init` lends MIND's own partitions and nothing else

**Type:** init, tests · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** I / 352 · **Constitution:** MC-3.1, MC-4.x (storage), MC-12.1

## Problem

MOB's request: `KRN/2026-12-16T1528Z-MOB-mind-core-on-a-gpt-disk-beside-windows.md`, narrowed by `KRN/2026-12-16T1546Z-MOB-correction-mind-already-reads-the-gpt-beside-windows.md`. The maintainer wants MIND as a second system on UN-F9B's own disk (Windows on a GPT disk, 64 GiB left free; `docs/boards/un-f9b-intel-n95-touch.md`).

**What works today** (MOB's boot of 2026-12-16 from a USB disk):
- `init` reads the internal disk's GPT, names its four partitions, and gives `vfs_server` none of them.

**What is missing:**
- The rule by which `init` lends MIND's own partitions when MIND is installed on such a disk.

## Plan

1. **MIND's partitions on a shared GPT disk:**
   - **The boot volume:** the partition the loader was loaded from, by its identity in `BootInfo.boot_volume` (its unique GUID), never by index or by type alone. MIND's boot volume has the EFI system partition's type there, as Windows' does.
   - **The store:** by `GPT_STORE` (`libmind/src/partition.rs`), as now, preferring the boot disk's (307-KRN-0377).
   - **Any other MIND partition** (a log volume, if one is kept apart) gets a type GUID of MIND's own, named in `libmind/src/partition.rs`.
   - **Every other partition stays unlent:** Windows' EFI, MSR, its data and recovery partitions, or any other system's.
2. **No write outside MIND's partitions.** Nothing MIND runs opens a sector outside them, in use or at a restart.

## Acceptance criteria

1. **Host tests of the choice.** A GPT disk carrying an EFI partition of another system, MSR, a basic data partition and a recovery partition, beside MIND's boot volume and store: only MIND's are chosen.
2. **QEMU, x86 and aarch64.** A GPT disk with fake Windows partitions of known content, booted from MIND's own partition on it, through the normal and store suites.
   - The other partitions' SHA-256 are equal before and after (MC-12.1).
   - So are the primary and backup GPT headers' entries for them.
3. **On UN-F9B,** after 352-UPD-0063 installs MIND into the free range: Windows still boots, and its partitions' hashes are unchanged where readable. Recorded, not assumed.

## Related

- 352-UPD-0063: the installer into a free extent, and the boot entry.
- 307-KRN-0377.
- `docs/boards/un-f9b-intel-n95-touch.md`.
