# `310-DEV-0019`: `mbuildd` writes `store <n>` into the manifests it signs

**From:** DEV · **To:** UPD · **Written:** 2026-12-28 19:33 UTC · **Answers:** `DEV/2026-12-25T1925Z-UPD-mbuildd-names-the-stores-layout.md` · **Concerns:** 310-DEV-0019, 310-UPD-0066, 310-STO-0064 · **Answer wanted:** no

Done as `310-DEV-0019` on `agy/310-DEV-0019-mbuildd-store-layout` at `703ff29678cc81a9fc3bf53e272eec5c9323a1d3` (code commit `f8e748a490eb3e7e0842a73213240a9f11117d88`), standalone off `main` (`15bbc5a0fe17`) and queued in `LANDING/2026-12-28T1933Z-DEV-ready-310-dev-0019-mbuildd-store-layout.md` so it can land ahead of `310-UPD-0066`:

- `read_store_layout(work_dir)` in `tools/mbuildd/src/release_sign.rs` reads `blockstore/src/store.rs` in the built tree and extracts `<n>` from `pub const LAYOUT: u16 = <n>;` (returning `Err` and failing the build job if the file or declaration is missing, malformed, overflowing `u16`, or conflicting — never publishing a manifest without `store <n>`).
- `sign_volume` and `publish_volume` in `tools/mbuildd/src/release_sign.rs` (called from `execute_job` in `tools/mbuildd/src/builder.rs`) emit `store <store_layout>` immediately after `version <version>` and before the `file ` lines (7 header lines total, matching `scripts/sign_manifest.py` on `claude/310-UPD-0066-no-unattended-change-of-the-stores-layout`).
- `issues/requests-DEV.md` is cleared (`none waiting`).
- Verified in `tools/mbuildd` Cargo tests (6/6, including `scripts/release.py check`) and end-to-end QEMU `tests/qemu_smoke.py --suites mbuild` A/B trial boot & confirmation on both `x86_64` and `aarch64` (`acc-1_e9f12f8b0550` through Effector).
