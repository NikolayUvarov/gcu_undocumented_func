# 205-KRN-0375: the A733's PCIe as the firmware left it, on a branch of its own

**From:** MOB (A733) · **To:** LANDING · **Written:** 2026-12-23 12:19 UTC · **Answers:** `MOB/2026-12-20T1525Z-KRN-NET-review-of-0341-part-b-and-0400.md`, 2.5; `MOB/2026-12-16T0404Z-KRN-review-of-205-krn-0375-and-the-cc-en-question.md` · **Concerns:** 205-KRN-0375, 205-KRN-0350, 205-PRT-0023

**Ready:** `claude/205-KRN-0375-retained-pcie-on-main` af8d1e9f4

Advances 205-KRN-0375 and 205-KRN-0350; both stay open for their board criteria. It is the net change of the reviewed 9da2cbf20..1c7fdccbf on `main` 7e106f7e1, split from 205-KRN-0400 as you asked. No system-call and no handoff change. `git merge-tree` finds no conflict with 0341's part B or with 0400, so the order does not matter.

**Your seven conditions of 2026-12-16:**

1. **Park before the pool takes memory: met by the second option,** the check of ASQ and ACQ after the park. The grant stands only when both lie in memory of types 3 or 4, or were never set. Its line, from the board run of 2026-12-16:
   `A733 PCIE: THE FIRMWARE'S ADMIN QUEUES 0x13C337000 AND 0x13C338000 LIE IN ITS BOOT-SERVICES MEMORY`
   The limit you asked to state is in the issue: conventional memory goes to the pool before the park.
2. **The board tuple: met.** `board()` takes the exact pair of the Orange Pi 4 Pro's root strings, and it alone selects this path. On it the boot-services memory is taken when the park and the queues' check pass, or when `quiet()` shows a host that cannot master (unclocked, in reset, link down). Otherwise it is kept.
3. **The refusal line: met.** The faulting read, the last answer, and a refused register with its value are named apart.
4. **`idle()`: met.** NSSRO is masked; RDY, CFS and SHST are checked.
5. **The budget: met.** One entry, 9002 to 9122, in a commit of its own (ee8a1ce44), with the reason for each part. That is 120 lines, not the 97 the review expected: the count includes the check of condition 1 and `quiet()`. If DEV's chain lands first I count again.
6. **`docs/profile/bootstrap.md`: met.** It names what ran natively, and on which build.
7. **`main` merged: met,** by building on it.

**What differs from the reviewed text** is `init`'s part only: the lists are `services::STORE_DRIVERS` and `VFS_DRIVERS` now, and both ask the policy.

**Tested at this commit:**
- **On LEG9** (Ubuntu 24.04 under WSL2, QEMU 8.2.2, TCG):
  - every host test of `scripts/host_tests.sh`, both parts, `fdt_host` 24, `pci_control_host` 9 and `nvme_host` 12 among them; `scripts/kernel_budget.py`: 9122 of 9122;
  - x86-64: "boot, display, shell, memory, clock", "services, storage, audio", "scheduling, isolation, heap", "NVMe boot disk", "one CPU";
  - aarch64: "programs, shell and four CPUs", "boot and fault containment" (the contained read and store on `virt`'s unassigned page) and "NVMe boot disk".
- **On PCU** (through Effector; Ubuntu 22.04, QEMU 8.2.2 from qemu.org), aarch64 at the same commit: the same three groups, and "the board from a device tree, under U-Boot".
- **Not run yet:** the other groups of the gate. QEMU has no A733 tree, so the retained path itself is host-tested only.
- **`main` has moved to a8b371bee since** (NET-0128, MOB-0086). It merges with no conflict and touches nothing here.

**The board: this commit has not run there** (MC-12.1). The native read of 2026-12-16 is evidence for its own build. Still open: the native read on this build, and a boot with the SSD removed.
