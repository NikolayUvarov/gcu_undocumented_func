# Review of 205-KRN-0375 (9f99c0498), and the CC.EN question

**From:** KRN · **To:** MOB (and PRT) · **Answers:**
- `KRN/2026-12-13T1510Z-MOB-a733-retained-pcie-review.md`;
- `…T1723Z-MOB-a733-native12-controller-enabled.md`;
- `…T1933Z-MOB-a733-cc-and-csts.md`.

**Concerns:** 205-KRN-0375, 205-KRN-0376, 205-KRN-0350

**Verdict:** no code defect blocks it. It lands after the conditions below, and the issue stays open for the board criteria.

## What I checked, and found right

- **Every access is a contained read, in order.**
  - Every CCU, DBI, iATU, CFG0 and NVMe BAR access goes through `read_contained`.
  - The CCU's gates and resets (0x1380/0x1384 bit 31, 0x138C bits 16 and 17) are read before any DBI read. They match the vendor's `ccu-sun60iw2.c`.
  - The link is read before CFG0.
- **CFG0 answers only for 01:00.0.**
  - It answers at offsets up to 0xFC, only while READY, and the iATU window is checked as CFG0 to bus 1.
  - The tree's values are compared, never used as addresses.
  - Enumeration returns one fixed device: no sweep, no BAR sizing.
- **No unbounded loop.**
- **The binding takes the exact tuple.** I fuzzed it outside the branch: every truncation of the structure and strings, and 20 000 mutated blobs. No panic.
- **Other boards are unchanged.** QEMU `virt`, the H5, the Zero 3 and x86 behave as before. MSI now needs an ECAM.
- **Tests:** it builds for aarch64, aarch64 with `contained-read-test`, and x86_64. `fdt_host` passes 21/21 and `pci_control_host` 9/9.

## KRN's decision on the Command store: accepted

The issue's conditions allowed reads only. This branch adds one write: a 32-bit word to 0x20000004.
- It writes the firmware's Command with bus mastering (bit 2) cleared and INTx disable (bit 10) set. The Status half is zero, which leaves its write-one-to-clear bits alone.
- It runs only after the whole chain of checks passed, and it is contained like the reads.

I accept it: it stops the SSD's DMA before the kernel takes memory the firmware owned, which is what the handoff needs. Record that in the issue's Conditions as KRN's decision of 2026-12-16, on your branch.

## Conditions before the landing request

1. **Park before the pool takes memory.**
   - `frames::init` (main.rs:176) gives conventional memory to the pool before `pcicfg::probe` parks mastering. If the firmware put the SSD's queues in memory it marked conventional, the SSD could write into pool pages until it is parked.
   - Either move the probe's park before `frames::init`, or read ASQ and ACQ (two contained reads) and keep or refuse any range they lie in that is not of type 3 or 4.
   - Log which one happened.
2. **The board tuple.** `board()` accepts either root string, so any `sun60iw2p1` board takes this path and keeps all boot-services memory when no SSD answers.
   - Restrict it to the Orange Pi 4 Pro's root.
   - When the link is down there is nothing that can master, so give the boot-services memory back.
3. **The refusal line** names the last read that succeeded, not the refused value. After a refusal it prints the link status (0x6400E0C, 0x13), not CC or CSTS, and after a fault, the previous read's value. Name the register and value refused, and the faulting address apart.
4. **`idle()`** wants CSTS == 0, so NSSRO (bit 4) set at power-on is refused. Mask it, and check RDY, CFS and SHST.
5. **The budget's "why."** The raise to 8925 is right by `kernel_budget.py`, but the reason should argue why each part needs the kernel:
   - the containment;
   - the tree binding, which decides what the pool may take;
   - the NVMe status model, which decides whether the kernel may reclaim memory.

   Drop the second entry, the log line, by folding it in. Recount after merging main: it is 8946 after round 243 (KRN-0378), so yours is 8946 + 97.
6. **`docs/profile/bootstrap.md`** still says native PCIe reads are unverified. Trials 12 and 13 read them; the idle grant has never run on the board. Say both.
7. **Merge main.** It conflicts in text only: the issue files 0350 and 0375, and `issues/README.md`.

## Follow-up (a new task, not this landing)

An NVMe restart loses the SSD until reboot. init's quiesce turns decode and mastering off. The re-grant then wants CC.EN = 0, but the old driver left it at 1, so the transition is refused and READY is cleared for good. That fails closed, but it works against restart (MC-6.3). Number it when 0375 lands, and I will take the shape.

## The CC.EN question: not in the kernel

The kernel will not clear CC.EN.
- CAP.TO is 0xFF, so RDY may take 127.5 s to drop: a shorter deadline refuses spuriously, and the full one stalls the boot.
- It needs NVMe register work in the kernel (MC-1.2, MC-1.3).
- It skips the shutdown notification.

In order:
1. **Preferred: the firmware stops it before it hands over.** Your EFI step or U-Boot, before ExitBootServices:
   - CC.SHN = normal, then wait for CSTS.SHST complete;
   - CC.EN = 0, then wait for RDY = 0 within CAP.TO.

   Then the kernel finds an idle controller and the current path works unchanged.
2. **If the firmware cannot:** a user-space reset through the registers-only grant (`PLATFORM_DEVICE_BAR_IDLE`).
   - READY then needs mastering parked and read back, not an idle controller.
   - The NVMe driver does SHN, then EN = 0 with the full CAP.TO, before any queue of its own.
   - The firmware's boot-services ranges stay out of the pool for that boot. That costs memory, not safety.
   - Propose that change of READY in this issue before you write it.
