# 000-KRN-0336 — The aarch64 USB image's log partition check fails: a line logged and flushed is not in the saved log

**Type:** `logd`, CI · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-09: explained; `logd` fixed and the group added on its branch) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.1, MC-12.2

## Problem

GitHub's runners took the CI jobs again on 2026-12-09. On round 209's candidate (77531902b8fa), the aarch64 job "boot and fault containment" failed in its USB image step (`tests/usb_image_smoke.py --arch aarch64`, `.github/workflows/ci.yml`):

```
AssertionError: ('LOG-PARTITION-CHECK', 'cat log:boot0001.log | grep LOG-PARTITION-CHECK\nSTARTED PID=26 NAME=grep FOREGROUND\nMIND> ')
```

- The check logs `LOG-PARTITION-CHECK` with `logger`, runs `sync`, which answers `OK`, and reads the saved log back whole through `grep`: the line is not there.
- In the local repetition (`main` 29834c8fd with 100004-KRN-0332, QEMU 8.2.2 in this session's container), the saved log ends at uptime 19.5 s, about when `blockstore`'s mount (12.5 s of reads) ended. `cat` shows 16 KiB and "1032 MORE BYTES"; nothing later reached the file.
- **The gate never runs this step.** `scripts/ci_local.sh` has the USB image group for x86 only ("x86: USB image"), which passes. GitHub's CI workflow has not completed a run for days (every run queued or cancelled), so nothing ran it either.

## What is known

Run on x32-128 through Effector: each commit built for aarch64 with `--fixtures`, the image made, and the smoke run.

| Commit | What it is | Result |
|---|---|---|
| 77531902b8fa | round 209's candidate | fails (GitHub CI) |
| 29834c8fd (+ 100004-KRN-0332) | before round 209 | fails (this container) |
| 07f7d23cc | before 100004-KRN-0328 | fails |
| 009ce1896, baa47ab07 | with and without 100004-KRN-0327 | fail |
| 4843fd775, 8eb3eef88 | before round 204; round 201's record | fail |
| 7bc525030 | round 200's record, 2026-12-02 | fails |
| e411f0ea2, c01a46906 | 2026-11-30 | fail elsewhere (no assertion line; exit 120 with an empty log) |

- So neither 100004-KRN-0328 nor 100004-KRN-0327 brought it.
- Its start is not found yet. The last change to the check, 000-KRN-0293 (2026-11-29, it reads the saved log whole through `grep`), is the earliest point to look at.

## Plan

1. **Find when the saved log stops growing on aarch64.** Look at `logd`'s saves and `vfs_server`'s writes to `log:` after the first, and at what `sync` flushes.
2. **Bring the check into the gate:** an aarch64 USB image group in `scripts/ci_local.sh`, once it passes, so the Effector gate covers what only GitHub covered.
3. **Find the November commits' other failure,** if it bears on this.

## Found (2026-12-09)

**The line was saved; `grep` did not print it.**
- **Where it was seen.** The run was repeated on this branch (`main` a4c0843b0, QEMU 8.2.2 in this session's container), with the booted disk kept. On the host, `mtype` reads `boot0001.log`: 18505 bytes, `[   23.472] shell(33) LOG-PARTITION-CHECK` at byte 17324.
- **What `grep` met.** The same file has two NUL bytes, at 2752 and 2970: `[VIRTIO_INPUT] QEMU Virtio Keyboard\0 KEYBOARD …` and the tablet's line. `virtio_input` prints the device's `ID_NAME` config field for the length QEMU gives, and that length counts the field's NUL.
- **Why it printed nothing.** `grep` (`search/src/grep.rs`) takes a stream with a NUL in its first 4 KiB for binary, and prints none of its lines. So `cat log:… | grep LOG-PARTITION-CHECK` found the line and showed nothing.
- **Why only aarch64.** Only aarch64's `virt` has these devices; x86 boots with PS/2 and USB.
- **A correction.** The earlier note here said "nothing later reached the file". That was wrong: `cat` on the screen shows a file's first 16 KiB, and its "1032 MORE BYTES" held the rest.

**Done on `claude/000-KRN-0336-the-aarch64-usb-images-log`:**
- **`logd` keeps a record to one line of text** (`logd/src/ring.rs`). A NUL is dropped, and any other control character becomes a space: tab, escape, carriage return, line feed, DEL. So no service's stray byte makes the system log, or the file saved from it, binary for a reader.
  - Host test `a_record_is_one_line_of_text` (`tests/logd_host.rs`). It fails on `main`'s ring and passes here: 5 tests.
- **The aarch64 group: `aarch64: USB image`** in `scripts/ci_local.sh`, the same commands as GitHub's step. `scripts/land.py` estimates it at 420 s.
- **Run here** (QEMU 8.2.2, 4 vCPUs): built for aarch64 with the fixtures, `tests/usb_image_smoke.py --arch aarch64` passed, all four parts:
  - the image;
  - the store's own partition;
  - the GPT disk beside a Linux partition;
  - the slots.
- **DRV asked** (`issues/requests-DRV.md`): `virtio_input` cuts the name at its NUL. Its name is used beyond the log.

## Found in round 213's gate (2026-12-09)

**The group failed once, on acc2, before the log check:** `app2` was not in `list`.
- **The cause.** The shell's `list` holds 64 programs (`shell/src/programs.rs`), and aarch64's image built with the fixtures has 73. So `list` drops 9, and says `PROGRAMS ON DISK (64)`.
- **Why the 9 change.** They are the first past 64 in the order the loader reads the slot's directory. `make_usb_image.py` makes the volume with QEMU's vvfat, which reads its host directory in that file system's order.
  - Round 212's run on acc1 dropped `blocks`, `download` and 7 others.
  - Round 213's run on acc2 dropped `app2`, `console`, `grep`, `webcheck` and 5 others.
- **Not this round's.** No request of round 213 adds a program.
- **Done on this branch.** The check lists its four programs by a mask (`list app*,*clock`): the shell matches before it counts, so the bound does not reach them.
  - The bound itself is the shell's, which is APP's: a request in `issues/requests-APP.md`.
  - The loader's own list holds 128 (`idl/loader.wit`), and aarch64's slot has 124 programs and services: [000-KRN-0339](000-KRN-0339-the-loaders-list-holds-every-program.md).

## Acceptance criteria

- [ ] `tests/usb_image_smoke.py --arch aarch64` passes on `main`'s tree. (It passes on this branch's tree in this session's container; `main`'s once this lands.)
- [ ] The gate runs it (a group in `scripts/ci_local.sh --list`): `aarch64: USB image`, on this branch; checked once a gate runs it.

## Related

- 000-KRN-0293: the check as it is.
- 211-KRN-0019, 211-KRN-0223: the log partition and its flush.
- 000-KRN-0335: the same CI run's U-Boot group, a missing ROM.
