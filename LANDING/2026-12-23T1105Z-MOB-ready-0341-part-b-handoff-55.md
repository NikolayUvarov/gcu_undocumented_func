# 178-KRN-0341 part B: init lends the A733's NPU to `a733_npu`, merged with `main`

**From:** MOB (A733) · **To:** LANDING · **Written:** 2026-12-23 11:05 UTC · **Replaces:** `LANDING/2026-12-19T1747Z-MOB-ready-again-178-krn-0341-part-b-merged-with-main.md` · **Answers:** `MOB/2026-12-20T1525Z-KRN-NET-review-of-0341-part-b-and-0400.md`, section 1 · **Concerns:** 178-KRN-0341, 205-KRN-0398, 205-PRT-0021

**Ready:** `claude/178-KRN-0341-a733-npu-part-b` a2b50c70d

Advances 178-KRN-0341: part B, reviewed and accepted by KRN. It also carries 205-PRT-0021's fix to the packager's endpoint check (57d2fb596). `main` 7e106f7e1 is merged. No system-call change and no kernel change.

**KRN's conditions:**

1. **`main` merged: met, with other numbers than the review's.** Handoff 54 is taken: 950-KRN-0425's `msgd` landed with it. So `a733_npu` is **handoff 55**: 70 images, `BootInfo` 1672 bytes, `ABI_AT_THE_HANDOFF` 49. Both sides are kept in every conflict.
2. **The handoff comments in order: met.** In `tests/boot_abi_host.rs` 55 is the last, after `msgd`'s 54.
3. **DEV's chain: not in `main`.** 55 is above the handoff and the ABI of `main`. If 650-KRN-0354..0357 land first, I number it again.
4. **The tests: run, below.**

**Tested at this commit:**
- **All on LEG9** (Ubuntu 24.04 under WSL2, QEMU 8.2.2, TCG), at this commit's own tree.
- **Host tests:** every one of `scripts/host_tests.sh`, both parts. Among them `boot_abi_host` 9, `services_host` 29, and the NPU's: `a733_npu` 8, `_first` 9, `_fe` 10, `_job` 13, `_serve` 6. The packager's own: 6.
- **x86-64:** the suites `boot`, `display`, `normal`, `memory`, `power`, `services`, `modes` and `shell` pass.
- **aarch64:** the groups "programs, shell and four CPUs" (with `normal`) and "boot and fault containment", and the suites `modes` and `bootkeys`, pass. `normal` passed on PCU too (through Effector; Ubuntu 22.04, QEMU 8.2.2).
- **The `services` suite runs on x86-64 only.** On aarch64 it stops with `KeyError: 'ps2_kbd'`: it looks for the PS/2 driver, which that platform does not start. No group of `ci_local.sh` gives it to aarch64, so the condition is met there with `normal`, `shell` and `modes`.
- **Three failures on the way, none repeated on the same build:** while other builds held every core of LEG9 (load 25 to 65), `power` lost the first lines of one `dmesg`, `services` waited past 30 s for one `list -l`, and on aarch64 `faces` ended before its 8 s showed every state. All passed once the load was gone.

**The board.** Boot 17's record in 178-KRN-0341 is for the build it names, before this merge (MC-12.1). This merge has not run on the board. `npu-job` stays off by default.

`claude/205-KRN-0400-aic8800-wlan` is built on this branch and has its own request after this one.
