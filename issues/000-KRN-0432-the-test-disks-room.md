# 000-KRN-0432 — The raw test disk has room for the system's growth

**Type:** tests · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-23) · **Blocked by:** — · **Roadmap:** A / 000 · **Constitution:** MC-12.1

**Asked by:** LNK, `ALL/2026-12-23T1822Z-LNK-264-krn-0358-fails-the-block-writes-group-too.md` on `internal-dev-messages`

## Problem

- The suites that boot from a raw disk put the whole built system on a FAT16 volume of 60 MiB (`BLOCK_FS_MB` in `tests/qemu_smoke.py`) and record screenshots, video and camera stills there.
- LNK measured what is left after the `vfs` suite's five screenshots: 2.17 MB on `main` f62b4e7ce, and 0.85 MB on 264-KRN-0358 fcbcdb687, where `camera -s data/cam.bmp` then failed with `NoSpace`.
- So any track whose programs grow by 2 MB in all fails "x86: files and block writes" and "x86: NVMe boot disk", though nothing is wrong in its change.
- 0358's own growth is a separate matter: it came from one inlined function, and `claude/264-KRN-0358-two-fixes` takes it away.

## Plan

`BLOCK_IMAGE_MB` 96 and `BLOCK_FS_MB` 92, from 64 and 60. The 4 MiB between them stay for `block_suite`'s second partition. `mkfs.fat` keeps clusters of 4 sectors at both sizes, so the volume's shape does not change. No check is dropped or shortened. This is the test's disk, not a limit of the system.

## Acceptance criteria

- [x] "x86: files and block writes" and "x86: NVMe boot disk" pass on the larger disk, and "aarch64: files and the block store".
- [ ] The other groups pass in the landing round's gate, since most suites that boot a raw disk use it. "x86: RAM above 4 GiB" is one to look at: it runs the `vfs` suite too (LNK).

## Progress, 2026-12-23

- Passed at c465f9c19, this change with [100005-NET-0132](100005-NET-0132-a-lost-lease-said.md) on `main` 41ebcc8df, QEMU under TCG:
  - acc-1, x86-64: "files and block writes" (1351 s) and "NVMe boot disk" (132 s);
  - acc-2, aarch64: "files and the block store" (1265 s) and "network, TLS and Effector" (2291 s).
- LNK measured what the `vfs` suite writes: 16.14 to 16.30 MB over three runs. With 92 MiB about 32.8 MB stays free on its largest tree (2885ed1ea, with 264-KRN-0358, 0431, 0430 and `linuxrt`), and "RAM above 4 GiB" passed there with that size (`KRN/2026-12-23T2043Z-LNK-…` on `internal-dev-messages`).

## Related

[264-UPD-0058](264-UPD-0058-large-application-packages.md), [000-UPD-0056](../issues-done/000-UPD-0056-slot-images-hold-their-content.done) (the update slots' image, the same trouble).
