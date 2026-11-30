# Landing request: 100004-MOB-0019 — the Zero Plus2's expansion-board USB (HCI2, HCI3) in the card's tree; `usb_host` takes four EHCIs

**From:** MOB (with DRV for `usb_host`) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-MOB-0019-h5-expansion-usb` 940ed470f (`main` d2906ced6 merged)

**What it changes:**
- **`scripts/boards.toml`, `scripts/board_image.py`, `scripts/board_uboot.sh`:** a `tree-enable` key. For the Zero Plus2 it enables `ehci2`, `ohci2`, `ehci3` and `ohci3` through `CONFIG_DEVICE_TREE_INCLUDES`.
  - U-Boot's code is unchanged; only four `status` values change.
  - After the build, the firmware's tree is read with `pylibfdt`, and the firmware is refused unless all four are okay.
  - `SETTINGS` goes to 7.
  - The Zero Plus2's U-Boot is pinned anew: `d9f7287f…`, 761 253 bytes, the same bytes from two builds. The Zero 3's is unchanged.
- **`usb_host` and `libmind/src/usb.rs`:** four EHCI slot pairs in `mind::usb::EHCI`, and five OHCI buses.
  - The device handle bytes are laid out per controller kind, checked at compile time.
  - Each EHCI costs 904 KiB of DMA.
- **Tests:** `tests/board_image_test.py` for the key.
- **Records:**
  - the issue and its row;
  - the Zero Plus2 profile's rows (Device tree, USB, MC-1.5), its `tcb.md` and evidence;
  - `docs/boards/allwinner-first-boot.md` and `_RU`;
  - README's `usb_host` row.

**Why:** the maintainer plugged the Orange Pi Zero interface board into the H5 and wants all of it supported. Its two USB ports are HCI2 and HCI3, which the board's tree leaves disabled. The board's own micro-USB is HCI0, and the board takes its power through it.

**It advances:** 100004-MOB-0019. HCI3 waits for `init` to keep four `SUNXI_EHCI` nodes (`KRN/…-MOB-for-100004-mob-0019-…`). Not yet run on a board.

**Tested on LEG9:**
- `./02_build.sh` (x86);
- all of `scripts/host_tests.sh` with `MIND_SSHD`, including every `tests/usb_*_host.rs`;
- `tests/board_image_test.py` and `tests/build_and_write_args_test.py`;
- the `ci_local` groups, all PASS: "build (x86)", "build (x86 test programs)", "x86: USB image", "build (aarch64)" and "aarch64: programs, shell and four CPUs" (its `usb`, `ehci` and `ohci` suites passed);
- "x86: keys, shell, tools": PASS in one run at 940ed470f (656 s).
  - Three earlier runs failed at different waits while other jobs loaded LEG9 to 15–49.
  - Every suite of the group had passed in some run.

In `fast-test` (6311d0a0a).
