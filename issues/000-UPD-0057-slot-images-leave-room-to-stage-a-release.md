# 000-UPD-0057 — The suites' images with slots leave room to stage a release: round 215's updater ran out of space

**Type:** tests (`scripts/boot_slots.py`) · **Owner:** `UPD` · **Priority:** P1 · **Status:** in progress (2026-12-10: made on its branch) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.1, MC-12.2

## Problem

Round 215's candidate (53adb075ebc9, APP's telnet and VT100 emulator) failed two x86 groups.
- **`x86: network, TLS and Effector`,** in its `hubupdate` suite on acc1. The updater fetched release 6's 119 files from the hub. Then every write of `MIND/B/wm.elf` and of a blob was refused with `NoSpace`, four times each, and `VERSION 6 STAGED IN SLOT B` never came.
- **`x86: the updater and an update through the link`** on x32 ran past the group's 55 minutes. It stopped after `a key file one of the 2-of-3 root keys signed refused`; the `updater` suite next stages release 6 in slot B the same way. It takes about 21 minutes when it passes.

The cause is how large these images are.
- `needed_megabytes` (000-UPD-0056) sizes an image for the files it is made with.
- These suites make one with release 5 in slot A alone. The updater then stages release 6 on it, as slot B's files and in its blob store of kept releases (351-UPD-0033). That is about twice a release again.
- Rounded up to 64 MiB, the image had room for that only while the build was small enough. APP's new program and library crossed it.
- It is not APP's code: its request adds a program, as any request may.

## Plan

- For an image with slots, `needed_megabytes` counts slot A's files twice more: the other slot and the blob store.
- An image without slots is sized as before.
- The suites keep calling `Image.create` as they do. Those that ask for a size keep it when it is larger.

## Acceptance criteria

- [x] `tests/boot_slots_test.py` (in `scripts/host_tests.sh`): an image without slots as before; slot A alone, and both slots, leave room for twice slot A.
- [ ] Round 215's candidate with this change: the `hubupdate` and `updater` suites pass on x86 (here, then in a landing gate). Here: passed, see Progress; the gate is left.

## Progress

2026-12-10, in this session's container (4 CPUs, QEMU 8.2.2), on round 215's candidate 53adb075ebc9 with this branch merged, x86 built by `02_build.sh` and its test programs by `scripts/x86_fixtures.sh`:
- **`--suites hubupdate`:** passed. Release 6 was fetched from the hub and staged in slot B: 119 files, 19,307,843 bytes fetched.
- **`--suites updater`** with the gate's arguments: passed, 18 checks.
- **The same candidate with `main`'s `boot_slots.py`:** `hubupdate` failed as in the gate. The updater fetched up to file 107 of 119, and `VERSION 6 STAGED IN SLOT B` never came.
- **Round 215's `aarch64: the updater and the modes`** on acc1 stopped at the same step, past its 55 minutes. This change covers it too; aarch64 has not run here.

## Related

- 000-UPD-0056: the images grow to hold their files.
- 351-UPD-0033: the blob store of kept releases.
