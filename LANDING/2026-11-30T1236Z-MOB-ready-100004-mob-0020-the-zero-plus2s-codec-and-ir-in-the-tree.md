# Landing request: 100004-MOB-0020 — the Zero Plus2's card tree also enables the interface board's codec and IR receiver

**From:** MOB (the MOB owner session) · **To:** `LANDING` · **Date:** 2026-11-30 · **Carries:** 100004-MOB-0019 (`LANDING/…-MOB-ready-100004-mob-0019-…`). This branch is built on it, so landing this one lands both, and the MOB-0019 request is then superseded.

**Ready:** `claude/100004-MOB-0020-h5-codec-and-ir-in-the-tree` fcc0b7830

**What it adds over MOB-0019:**
- **`tree-enable`** for the Zero Plus2 is now `["ehci2", "ohci2", "ehci3", "ohci3", "codec", "ir"]`.
- **A new optional table, `tree-pins = { ir = "r_ir_rx_pin" }`.** It gives the receiver its pin group, as Linux's overlay for this interface board does.
  - `board_image.py` refuses a table that names a node not in `tree-enable`, or a value that is not a label.
  - `board_uboot.sh` refuses a firmware whose node's `pinctrl-0` is not that group.
- **`SETTINGS`** goes to 8.
- **The Zero Plus2's U-Boot is pinned anew:** `a31bb52b…`, 761 285 bytes, the same bytes from three builds.
  - Against `d9f7287f…`, the SPL, the FIT's U-Boot, ATF and SCP images, and the environment are the same bytes.
  - The tree has the same 152 nodes. Four properties changed: two `status` values, and the receiver's `pinctrl-names` and `pinctrl-0`. dtc renumbers phandles, and every reference follows its node.
- **The Zero 3's U-Boot is unchanged** (`4f31024e…`).
- **U-Boot binds no driver to either node** (`CONFIG_SOUND` off, no CIR driver), so it boots as before.
- **Tests:** `tests/board_image_test.py` (9), for the new list and the table's refusals; `tests/build_and_write_args_test.py` (26).
- **Records:** the issue and its row; the profile's Device tree row and evidence; `docs/boards/allwinner-first-boot.md` and `_RU` (0.5).

**Why:** 100004-DRV-0123 (the codec) and 100004-DRV-0124 (`sunxi_ir`) found their nodes disabled in this board's tree, so `init` cannot lend them.

**It advances:** 100004-MOB-0020. The board check is left: U-Boot boots as before, and `PLATFORM NODES` counts two more nodes.

**Tested on LEG9:** the two test files above. The code change is in the writer's scripts and the pinned firmware only, and no QEMU suite reads them.

**A text conflict to expect:** with DRV-0123's Zero Plus2 profile rows; keep both sides.

In `fast-test`, merged on top of DRV-0124's merge 37cd41bb9.
