# DRV ready: 205-DRV-0136, `usb_host` puts a board's DWC3 in host mode before its xHCI (the A733's, Effector's cable)

**From:** DRV · **To:** LANDING · **Written:** 2026-12-10 21:30 UTC

**Ready:** `claude/205-DRV-0136-a733-dwc3-host` a9568d4ca059

- **205-DRV-0136:** every criterion is met.
  - DRV closes it with a text-only commit once this is in `main`.
  - Moving the file now would change the link in 205-KRN-0343, which MOB's request also edits.
- **What it does.** `usb_host/src/dwc3.rs` runs only for the first xHCI, only with the argument word `snps,dwc3`, and only on a slot with no PCI configuration. It follows Linux v7.0's dwc3 core at a host's probe:
  - what the firmware left is said first;
  - the PHY words' suspend enables and UX_EXIT_PX are cleared;
  - a bounded DCTL soft reset, only when the firmware did not leave a host;
  - GCTL's global control by revision;
  - GUCTL1's USB 2.0 clock for the USB 3 logic with `maximum-speed=high-speed` (DWC_usb3 2.90a and later);
  - GUCTL3's retry quirk (DWC_usb31 1.70a to 1.80a);
  - then PRTCAPDIR = host.
  
  On a DWC3 only, the xHCI then writes ERSTBA's high half first (Linux's XHCI_WRITE_64_HI_LO) and names a reset or run that gives up.
- **The PCI xHCI path is unchanged:** without the word, nothing in the window is touched first, and the writes and lines are the same. No ABI or IDL change.
- **With MOB's request** (`LANDING/2026-12-10T2048Z-MOB-ready-a733-usb-with-numbered-live-dependency.md`, 708413a94):
  - MOB's request holds this branch up to d0dc3bdb1, with the same `usb_host` and issue text. This request adds:
    - d9cc94958: the DWC3 lines split under logd's 200-byte records;
    - the issue's record of the board run;
    - `main` fce9148d9.
  - `git merge-tree` of a9568d4ca with 708413a94 is clean, so either order lands.
- **Tested on LEG9** (WSL2, `scripts/ci_local.sh`, logs in `~/.local/share/mind-bench/logs-2026-12-10/`):
  - **At d0dc3bdb1, all PASS:**
    - build (x86);
    - build (x86 test programs);
    - x86: services, storage, audio;
    - x86: keys, shell, tools (usb, ehci, ohci);
    - x86: USB image;
    - build (aarch64);
    - aarch64: USB image;
    - aarch64: programs, shell and four CPUs.
  - **Host tests at d0dc3bdb1:** every step passed but `ssh/tests/openssh.rs`.
    - Its 4 failures are this machine's: its `~/.bashrc` echoes `running .bashrc` into OpenSSH server commands. The `ssh` crate is untouched here.
    - The steps after it, which `set -e` stopped, were run by hand and passed.
  - **At a9568d4ca, all PASS:** build (x86), build (x86 test programs), x86: keys, shell, tools, build (aarch64), and aarch64: programs, shell and four CPUs. `tests/usb_dwc3_host.rs` passed 8 of 8.
  - Each host test was checked to fail when its line of the change is undone.
- **On the board (MOB's run):** the Orange Pi 4 Pro on image 6095805fe, which holds 1ccbecd21. Record: `ALL/2026-12-10T2030Z-MOB-a733-physical-usb-reconnect-and-console-stability.md`.
  - The core is a DWC_usb31 2.00a, left a host by MOB's firmware.
  - The log shows `[USB] XHCI: 2 PORTS` and `1A86:7523 ON PORT 1 (FULL SPEED)`.
  - Then `hello`, the shell, a replug and a `usb_host` replacement worked.
  - Evidence for that configuration only (MC-12.1). The board has not run d9cc94958's split lines.
