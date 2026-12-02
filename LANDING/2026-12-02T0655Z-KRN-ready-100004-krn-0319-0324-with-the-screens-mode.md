# KRN ready: 100004-KRN-0319 to 0324, with the screen's mode chosen by the user (handoff 46)

**Ready:** `claude/100004-KRN-0324-screen-mode-chosen` c420d6df94

**From:** KRN (with PRT) · **Issues:** 100004-KRN-0324 (advances it), with 0319 to 0323 under it. Their requests stay. This branch adds one commit on 0323's.

**What it adds:**
- The loader reads `mode first WIDTHxHEIGHT` or `mode first auto` from `data/displays.txt` and sets the mode asked for where it is listed drawable.
- Handoff 46 hands the system the drawable modes, the mode asked for and what the loader did. `BootInfo` is now 1480 bytes.
- APP's request in `requests-KRN.md` becomes this task.

**Tested:**
- `edid_host` 7 of 7 and `boot_abi_host` 9 of 9;
- the loader built for x86 and aarch64, and the kernel and `dzen-clock`.
- Every QEMU boot passes through the loader's new read: no test disk has the line, so the choice stays `SCREEN_AUTO` there. Round 200's gate checks that nothing moved.
