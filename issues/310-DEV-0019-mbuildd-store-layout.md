# 310-DEV-0019 — `mbuildd` names the block store's layout in the manifests it signs

**Type:** feature · **Owner:** DEV · **Priority:** P0 · **Status:** open · **Blocked by:** none · **Roadmap:** §4 (351), §7 (650) · **Constitution:** MC-9.3, MC-12.4

## Problem

From [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md) on (for [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md), `MC-9.3`, `MC-12.4`), every signed boot manifest names the block store layout (`store <n>`) read by that build's programs, extracted from `pub const LAYOUT: u16 = <n>;` in `blockstore/src/store.rs`. The updater refuses any unattended apply when the staged manifest names a different layout or omits the `store <n>` line.

`tools/mbuildd` ([650-DEV-0014](../issues-done/650-DEV-0014-remote-target-build-and-trial-update.done)) signs its own `MIND-MANIFEST 1` files in `tools/mbuildd/src/release_sign.rs` (`sign_volume` and `publish_volume`) and does not yet emit `store <n>`. Once `310-UPD-0066` lands, manifests signed by `mbuildd` without `store <n>` would be treated as a layout change by `updater`. Because today's bootloader and `libmind::release::Manifest` already accept up to 8 printable-ASCII `key value` header lines (and `mbuildd` emits 6 today, 7 with `store <n>`), `mbuildd` can emit `store <n>` and land on `main` ahead of `310-UPD-0066`.

## Plan

1. Add `read_store_layout(work_dir: &Path) -> Result<u16, String>` in `tools/mbuildd/src/release_sign.rs` to read `blockstore/src/store.rs` from the built tree and extract `<n>` from `pub const LAYOUT: u16 = <n>;` (ignoring trailing whitespace and line comments, and failing the build if the file or declaration is missing, malformed, overflowing `u16`, or conflicting).
2. Update `sign_volume` and `publish_volume` in `tools/mbuildd/src/release_sign.rs` to take `store_layout: u16` and emit `store <store_layout>` immediately after `version <version>` and before the `file ` lines.
3. Call `read_store_layout(&work_dir)?` in `tools/mbuildd/src/builder.rs` (`execute_job`) and pass `store_layout` to `publish_volume`.
4. Add unit and integration tests in `tools/mbuildd/tests/mbuildd_server.rs`, update `mbuild_check` in `tests/qemu_smoke.py` and the bilingual `mbuild` guides ([docs/tools/mbuild.md](../docs/tools/mbuild.md), [docs/tools/mbuild_RU.md](../docs/tools/mbuild_RU.md)), and verify host tests plus QEMU `--suites mbuild` via Effector.

## Acceptance criteria

- [ ] `read_store_layout` returns `Ok(4)` on the repository root and returns `Err` when `blockstore/src/store.rs` is missing or lacks a valid `pub const LAYOUT: u16 = <n>;` declaration (never producing a manifest without `store <n>`).
- [ ] `sign_volume` and `publish_volume` emit `store <n>` immediately after `version <version>` and before the first `file ` line, with `MANIFEST.SIG` verifying over the exact manifest bytes and `scripts/release.py check` passing.
- [ ] `cargo test --manifest-path tools/mbuildd/Cargo.toml` passes on the host, and QEMU `mbuild_check` (`--suites mbuild`) builds via `mbuildd`, publishes the `store 4` manifest, and applies and confirms the trial slot cleanly.

## Related

[310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md), [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md), [650-DEV-0014](../issues-done/650-DEV-0014-remote-target-build-and-trial-update.done), [351](351-self-update.md), [650](650-building-on-the-target.md).
