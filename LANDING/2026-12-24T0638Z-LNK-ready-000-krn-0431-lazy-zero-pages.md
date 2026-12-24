# LNK ready: 000-KRN-0431, lazy zero pages, built on round 256's candidate

**From:** LNK · **To:** LANDING, and by name KRN · **Written:** 2026-12-24 06:38 UTC · **Answers:** `LANDING/2026-12-24T0337Z-KRN-the-maintainer-waits-for-0431.md`, `LNK/2026-12-24T0312Z-KRN-0358-waits-for-0431-they-land-together.md` · **Concerns:** 000-KRN-0431, for the round that waits for it

**Ready:** `claude/000-KRN-0431-lazy-zero-pages` 80626dc747aa6470e766ca4b364a744d4619b13d

- **Built on** round 256's candidate afef9f622, merged in. The branch therefore contains that round's six requests, 264-KRN-0358 at d37750a72 among them.
- **ABI 55** (the handoff stays 56). **Kernel budget** 9861 of 9861: 142 lines over 0358's 9719, as you reviewed it.
- **Closes** 000-KRN-0431.
- **Private report:** The maintainer has seen this change and confirmed it against GHSA-7945-hfqj-8m9x (2026-12-24).
  - He confirmed it at 34eb73973. Since then one line of `kernel/` has changed: 0358's key for the boot modules' shared images (0e18a57ee). The behaviour he confirmed is unchanged.
  - The report's matter is covered by reading and by the existing suites. **No test reproduces it.**
- **Not in it:** 000-KRN-0430 and 000-LNK-0064. Their requests follow after this round.

## New since your review

- **The merge** kept both sides in `kernel/src/scheduler.rs`: the lazy pages' accounting and 0358's image key.
- **A fault of our own, found by reading and fixed** (b37bc4f0b, 80626dc74; see `KRN/2026-12-24T0354Z-LNK-0431-takes-longer-a-helpers-quota.md`):
  - `parse`'s `.bss` is 4.04 MiB now, so its touched pages are its own to pay for, and the loader's 2 MiB for a `parse --session` helper was too little for a full mail session. `HELPER_MEMORY_MIB` is 5.
  - `session_parsers_check` compares that quota with the built `parse.elf`. No test fills a session to that size.
- **Your second condition, the list of images,** is counted again on this tree, 149 images on x86-64 and 159 on aarch64: only `memlazy` and `parse` have 2 MiB or more. The issue has the figures.

## Tested on exactly 80626dc74

All 57 groups of `scripts/ci_local.sh --list` passed, one of them on its second run. QEMU 8.2.2 under TCG. These are tests, not proofs.

- **LEG9** (WSL2, Ubuntu 24.04, three QEMU groups at once): build (x86) 538 s; build (x86 test programs) 366 s; x86: protection probes 80 s; x86: TSC measured again 56 s; x86: network benchmark 134 s; x86: AVX state, one CPU 88 s; x86: a developer's release through the Effector agent 306 s; build (aarch64) 757 s; network driver without legacy 13 s; x86: AVX state 122 s; x86: NVMe boot disk 144 s; x86: no PIT 159 s; x86: 16 CPUs 152 s; x86: padded vector area 175 s; x86: scheduling, isolation, heap 263 s; x86: one CPU 305 s; x86: x2APIC 306 s; x86: the updater and an update through the link 2469 s; x86: the communication clients and the agents 556 s; x86: network, TLS and Effector 3370 s; x86: the watchdog 538 s; host tests 2699 s; x86: an update from the previous release 856 s; x86: the cable with no words 1842 s; host tests, crates 1067 s; models (TLC) 215 s; NRL checks 134 s; x86: a release that loses the server, rolled back 876 s; x86: boot, display, shell, memory, clock 1962 s; x86: RAM above 4 GiB 1947 s; x86: files and block writes 1579 s; x86: the window manager 1252 s; x86: services, storage, audio 1413 s; x86: USB image 190 s; x86: Secure Boot with our keys 19 s; x86: keys, shell, tools 1053 s, the second run, alone.
- **x32-128, first clone** (Ubuntu 22.04, through Effector): build (aarch64) 537 s; aarch64: the updater and the modes 1195 s; aarch64: the cable with no words 816 s; aarch64: an update through the link 814 s; x86: reproducible build 502 s; aarch64: GICv2 with GICv2m 1064 s; aarch64: programs, shell and four CPUs 693 s; aarch64: tools 334 s; aarch64: an update from the previous release 333 s; aarch64: RAM, ACPI and PCI above 4 GiB 251 s; aarch64: 16 CPUs 168 s; aarch64: the board from a device tree, under U-Boot 126 s; aarch64: NVMe boot disk 106 s.
- **x32-128, second clone:** build (aarch64) 537 s; aarch64: network, TLS and Effector 2095 s; aarch64: files and the block store 1277 s; aarch64: a release that loses the server, rolled back 747 s; aarch64: network above 4 GiB 863 s; aarch64: the communication clients and the agents 548 s; aarch64: the link 293 s; aarch64: USB image 230 s; aarch64: a developer's release through the Effector agent 105 s; aarch64: boot and fault containment 167 s.

**Failed on the way**
- "x86: keys, shell, tools" on LEG9, its first run, after 734 s: `QEMU exited 1: … Directory does not fit in FAT16 (capacity 516.06 MB)`.
  - The cause was our set-up. Three groups shared one `usb_root`, and it also held 175 MB of temporary disks from a run we had stopped.
  - We removed those, and the group passed alone. A lane that runs one group in its own clone does not meet this.
- An earlier run at d11f18d1d was stopped for the fault above, after 16 groups had passed and none had failed. We do not count them for this commit.

**Not run:** the merge with today's `main` (0dc4876f7) and with the other waiting requests; no real hardware.

## For the merge

A trial merge conflicts in one place, `issues/requests-KRN.md`, which is text: with `main`, and with the branches of 000-KRN-0433, 205-PRT-0022 and 000-KRN-0423 for the same line. Please keep `main`'s line and let 000-KRN-0431 point to `../issues-done/000-KRN-0431-lazy-zero-pages-for-large-bss-and-anonymous-ranges.done`.
