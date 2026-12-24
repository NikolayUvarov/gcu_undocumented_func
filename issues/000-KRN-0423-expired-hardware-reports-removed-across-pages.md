# 000-KRN-0423 — Expired hardware reports removed across every page of the log volume's listing

**Type:** `init` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-24) · **Blocked by:** — · **Roadmap:** — · **Constitution:** MC-12.1, MC-12.3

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

- [x] **A host test over a FAT fixture:**
  - the recent reports first, the expired ones on later pages;
  - all expired ones are gone, no current or unrelated file is touched;
  - a removal that fails midway is said, and the rest goes on.
- [x] The QEMU suite that writes hardware reports, run with a fixture volume holding more than one page of them.

## Progress, 2026-12-24

Made on `claude/000-KRN-0423-expired-reports`:

- **`init/src/reports.rs`**, free of IPC: `this_boot` reads the whole listing first; `sweep` then walks it again, removes what is out of the window a page at a time, and goes on past the entries that stay. The names it takes are `hwNNNN.txt` alone.
- **What it says:** one line with how many reports left and how many did not, when there is something to say, and whether the listing broke off. The boot goes on.
- **The boot's number for its log** is now read without a second removal.
- **`tests/reports_host.rs`**, 5 tests over a FAT volume of `vfs_server`'s own writer: the Ryzen's volume of boot 154 (68 expired reports behind the recent ones), any order and counts around a page, reports that do not go, a listing that breaks off, and a volume that lists what it removed.
- **`tests/usb_image_smoke.py`:** the GPT disk's log partition holds 49 current and 46 expired reports of boot 154 before MIND Core starts; the host then finds the current ones, this boot's and `hw12.txt` alone.

**Passed at 5e8cb2be7** (x32, QEMU): "x86: USB image" and "aarch64: USB image", 46 expired reports gone and 49 current ones kept in each.

## Related

[174-KRN-0038](../issues-done/174-KRN-0038-hardware-report.done).
