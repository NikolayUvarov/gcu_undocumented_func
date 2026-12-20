# 000-KRN-0423 — Expired hardware reports removed across every page of the log volume's listing

**Type:** `init` · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-20) · **Blocked by:** — · **Roadmap:** — · **Constitution:** MC-12.1, MC-12.3

**Asked by:** MOB, 2026-12-14, in `requests-KRN.md` ("Hardware report retention on USB"), a follow-up to [174-KRN-0038](../issues-done/174-KRN-0038-hardware-report.done) · **Recorded:** 2026-12-20, by the kernel session

## Problem

- After the Ryzen's boot 154 (`issues-audit/2026-12-14-ryzen-hardware-audit.md`), the log volume held 50 boot logs but 118 hardware reports, 68 of them older than the retention window.
- `init/src/hardware.rs` `this_boot` finds the highest boot number across every page of the listing, but remembers only the first 16 report numbers for removal.
- VFS lists in FAT directory order. When the recent reports come first, the expired ones on later pages are never removed.
- The fault is in `init`, not in the Ryzen: any machine whose log volume fills in that order keeps its old reports.

## Plan

- Find the current boot number from the whole listing, as today, and keep that lookup reliable when a removal fails.
- **Remove expired reports page by page:** walk the listing, remove what is out of the window, and list again from where the walk was, so that a removal does not skip the entries after it.
- Remove only files named as hardware reports, never a current or an unrelated file.
- A partial listing or a failed removal is said once, in a line, and the boot goes on.

## Acceptance criteria

- [ ] **A host test over a FAT fixture:**
  - the recent reports first, the expired ones on later pages;
  - all expired ones are gone, no current or unrelated file is touched;
  - a removal that fails midway is said, and the rest goes on.
- [ ] The QEMU suite that writes hardware reports, run with a fixture volume holding more than one page of them.

## Related

[174-KRN-0038](../issues-done/174-KRN-0038-hardware-report.done).
