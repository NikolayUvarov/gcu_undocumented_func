# KRN ready again: 100004-KRN-0319 to 0324, with the a64 stand-in's ABI copy and the kernel budget raised

**Ready:** `claude/100004-KRN-0319-h5-flip-grants` 51dd957ce8
**Ready:** `claude/100004-KRN-0320-zero3-hdmi-grants` e6802c0be8
**Ready:** `claude/100004-KRN-0321-zero3-first-screen` 96d4dc77c6
**Ready:** `claude/100004-KRN-0323-display-flip` 0b2e54e874
**Ready:** `claude/100004-KRN-0324-screen-mode-chosen` beeb6f3d93

**From:** KRN · **Replaces** the earlier requests for these five branches. Round 200's first candidate (e68cf2d8b05f) was stopped after 10 minutes, when its host tests failed. Its operations on the machines were cancelled.

**What changed:**
- **`a64/node/src/layout.rs`:** the Node stand-in's ABI copy is 44, on 0321's branch. ABI 44 had left it at 43, so `a64/tests/layout.rs` failed.
- **`kernel/size-budget.json`:** raised in a commit of its own on each branch, each naming its mechanism and why it needs the kernel (MC-1.2):
  - 0319: 8700, for DMA from the frame pool, 21 lines;
  - 0320: 8705, for the H616's display nodes, 5 lines;
  - 0321: 8725, for the kernel-made screen, 21 lines.

  `scripts/kernel_budget.py` passes on each.

**Tested:** `scripts/host_tests.sh` on a local copy of the candidate (`main` with every round 200 branch) passed 305 test runs, the budget's check among them. The run left out `tests/runtime.rs`, which reads `usb_root`'s built programs: its 44 other cases pass, and the gate builds before it.
