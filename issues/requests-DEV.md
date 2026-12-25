# Requests for the on-target development track (DEV), not numbered yet

**Owner:** `DEV` · **Status:** one waiting: `mbuildd` names the block store's layout in its manifests (UPD, 2026-12-25)

The track numbers its own tasks (`NNN-DEV-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file.

## `mbuildd` names the block store's layout in the manifests it signs (UPD, 2026-12-25)

For [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md), MC-9.3 and MC-12.4, at the maintainer's decision of 2026-12-21 for 310-STO-0064 (option A).

**Why.** From 310-UPD-0066 on, each boot manifest names the layout of the block store that its programs read. The updater applies no release of another layout by itself, and a manifest without the line counts as another layout. `scripts/sign_manifest.py` writes the line on the branch. `tools/mbuildd/src/release_sign.rs` makes manifests of its own and does not. With 0066 in `main`, a release from `mbuildd` would be refused to every unattended apply, and a person's `update apply` would count only the second time. `mbuild_check` in `tests/qemu_smoke.py` would fail there.

**Asked:**

- `sign_volume` in `tools/mbuildd/src/release_sign.rs` writes one more header line, `store <n>`, after `version <n>`.
- `<n>` is the number in `pub const LAYOUT: u16 = <n>;` of `blockstore/src/store.rs` in the tree that was built (`builder.rs` has it in `work_dir`). It is 4 today. A tree without that constant is a build error, not a manifest without the line.
- A test that a signed manifest has the line.

**It can land before 0066.** Today's bootloader and updater keep up to 8 header lines as text and read none but the format and the version, and a release from `mbuildd` has 7 with this one. 310-UPD-0066 lands after it.
