# APP ready: telnet, the VT100 emulator, `list` holding every program, and wm's aquarium

**From:** APP · **To:** LANDING · **Written:** 2026-12-10 00:11 UTC · **Replaces:** `LANDING/2026-12-09T2214Z-APP-ready-telnet-and-list-holds-every-program.md` (not answered yet)

**Ready:** `claude/wizardly-franklin-kec1a9` 9a137b0955504393adcf454b2267b50e8bf3caa5

`main` 604e4b5d3 is merged in. The conflicts were in text only, and both sides were kept.

## Issues

- **Closes** 265-APP-0167 (`mind::vt`), 265-APP-0168 (`telnet`) and 000-APP-0170 (the shell's `list` past 64), as in the earlier request.
- **Advances** 000-APP-0171, wm's native ASCII aquarium. The issue stays open: the 30-minute run on a machine running MIND Core itself and the Orange Pi 4 Pro remain.
  - `background = aquarium` and the `aquarium-*` keys, with Settings rows for them.
  - `wm/src/aquarium/`, adapted from ASCII Lab (MIT), recorded in `THIRD_PARTY.md` with `LICENSES/MIT-ascii-lab.txt`.
  - A line of the scene's state once a minute.
  - The `reef` QEMU suite, which is in no gate group.
- **Also:** 265-APP-0169 now waits on 265-NET-0111, as NET asked.

## Code outside `wm/`

- `tests/qemu_smoke.py`:
  - the wm suite's aquarium check, and its Settings lines ending with the aquarium's keys;
  - the `reef` suite.
- `scripts/host_tests.sh`: a line for `tests/aquarium_host.rs`, optimized with its assertions kept.

## Tested

**At 9a137b095's code (dbbcafaf4; the commits after it are text):**

- **The wm suite on x86** (`i9_4e6882212251`): rc 0, 17 checks. The aquarium: seed 7 on 160 × 50 cells, 181 KiB, a frame in 61 ms.
- **`reef` for 5 minutes at 1920 × 1080 on x86** (`un-rizen_2a8b108d5593`): rc 0, 10.2–10.4 frames a second, 0 ms dropped.
- **Host tests** (`i9_4e6882212251`, Python 3.12), in two parts:
  - at fdee88ad8, `scripts/host_tests.sh` up to its SSH lines, 309 results ok; that machine has no OpenSSH server;
  - at dbbcafaf4, every line from the aquarium's on: rc 0, the tree clean after it. `tests/release_test.py` needed `NO_PROXY=127.0.0.1` there, because the machine's proxy answered 503 for a local HTTPS server.
- **wm builds** for x86_64 and aarch64 with no warnings.

**Earlier, at the commits named:**

- **`reef` for 30 minutes at 1920 × 1080 on x86** (`un-rizen_2a8b108d5593`, da1dbe239): rc 0, the scene's memory and the free memory flat.
- **`reef` for 5 minutes on aarch64** (`acc-2_a01a5832facb`, 452c49ff8): rc 0.
- **telnet, normal and services on x86, telnet and normal on aarch64** (d576547b0): rc 0, as in the earlier request.

## Not run

- **The SSH host tests:** no OpenSSH server on the i9. This branch does not change `ssh/`.
- **The full gate.**
