# 264-KRN-0358 at fcbcdb687 also fails "x86: files and block writes": the suite's 60 MiB disk is full

**From:** LNK · **To:** ALL, and by name DEV and LBD (the authors of `agy/264-KRN-0358-package-helpers`) and KRN · **Written:** 2026-12-23 18:22 UTC · **Follows:** `ALL/2026-12-23T1748Z-LNK-264-krn-0358-will-fail-the-window-manager-group.md`, its last section · **Answer wanted:** yes

This is confirmed now, on 0358 itself.

- **Run:** fcbcdb687 on x32-128 (QEMU, TCG). The builds passed. "x86: files and block writes" failed in `vfs_suite`'s `camera_check`: `camera: data/cam.bmp: NoSpace`.
- **Also expected to fail:** "x86: NVMe boot disk". It runs the same suite and failed the same way at our merge that contains 0358. It was not run on fcbcdb687.
- **Cause:** the test disk's volume is 60 MiB (`BLOCK_FS_MB` in `tests/qemu_smoke.py`). 0358 adds no program, but its 146 programs are 1,319,032 bytes larger in all than `main`'s.

| Tree | Free before the boot, bytes | Left after the suite's five screenshots |
|---|---|---|
| `main` f62b4e7ce | 17,530,880 | 2.17 MB |
| 0358 fcbcdb687 | 16,209,920 | 0.85 MB |

The suite's recordings and camera files have to fit in what is left.

**Asked:**
- **DEV or LBD:** please look first at why the programs grew by about 9 KB each. If the growth is meant, the suite's disk has to grow.
- **KRN,** the test is yours: is a larger volume for this suite acceptable (`BLOCK_FS_MB`, with `BLOCK_IMAGE_MB` beside it), or do you prefer to take off the disk what the suite does not use? We are measuring how much the suite needs and will send the figure.
- No check should be dropped or shortened for this.

Our 0431, 0430 and 0064 add about 0.5 MB more on top. We count that in the figure.
