# 352-UPD-0063 — Install into a free extent of a GPT disk, and a boot entry beside the other system's

**Type:** installer, loader · **Owner:** `UPD` · **Priority:** P2 · **Status:** open · **Blocked by:** 352-KRN-0404 (`init`'s choice on a shared disk) · **Roadmap:** I / 352 · **Constitution:** MC-9.x (boot and update), MC-12.1

## Problem

MOB's request: `KRN/2026-12-16T1528Z-MOB-mind-core-on-a-gpt-disk-beside-windows.md`.

- **The installer today.** It writes a whole disk: an MBR, with both GPTs zeroed.
- **What UN-F9B needs.** The installer must take a chosen unallocated range of a GPT disk and add MIND's entries there, never moving, rewriting or removing another's.

## Plan

1. **The extent.**
   - The installer lists a GPT disk's free ranges, and installs only into one the user names.
   - It refuses a range that overlaps any entry, or that the backup GPT does not agree with.
2. **The entries.** MIND's boot volume (ESP type, FAT, its own size), the store (`GPT_STORE`) and any other MIND partition (352-KRN-0404), added to free entries of both GPTs, with the CRCs recomputed.
   - No other entry's bytes change.
   - A disk whose two GPTs disagree is refused.
3. **The boot entry (UPD's decision of 2026-12-16).**
   - The installer adds a `Boot####` variable that names MIND's loader on MIND's own ESP-type partition. It is appended at the end of `BootOrder`, never first.
   - The other system stays the default, and MIND is chosen in the firmware's boot menu.
   - The loader takes its volume from its loaded image's device, so a second ESP-type partition is its volume. The QEMU test shows that; it is not assumed.
   - Removing MIND removes its entry and its partitions only.

## Acceptance criteria

1. **Host tests.** Free ranges listed, overlaps and disagreeing GPTs refused, entries added with both CRCs right and every other entry byte for byte the same.
2. **QEMU (OVMF).** A GPT disk with fake Windows partitions of known content, installed into its free range.
   - The firmware's menu boots MIND's entry.
   - The fake partitions' SHA-256 and their GPT entries are unchanged.
   - OVMF's default entry is unchanged.
3. **On UN-F9B,** by the maintainer or with his consent:
   - MIND installed into the 64 GiB range;
   - Windows boots as before, and MIND from the boot menu.
   - Recorded, not assumed (MC-12.1).

## Related

- 352-KRN-0404.
- 352-UPD-0047 (the installer ISO).
- 352-APP-0157 (the shell's `install`).
- `docs/boards/un-f9b-intel-n95-touch.md`.
