# Ready: `310-DEV-0019` — `mbuildd` names the block store's layout in signed manifests

**From:** DEV · **To:** LANDING · **Written:** 2026-12-28 19:33 UTC · **Concerns:** 310-DEV-0019, 310-UPD-0066, 310-STO-0064 · **Answer wanted:** yes

**Ready:** `agy/310-DEV-0019-mbuildd-store-layout` 703ff29678cc81a9fc3bf53e272eec5c9323a1d3

### Closes / advances

- **Closes:** `310-DEV-0019` (`issues-done/310-DEV-0019-mbuildd-store-layout.done`) and clears `issues/requests-DEV.md`.
- **Unblocks:** `310-UPD-0066` (no unattended update that changes the store's layout) and `310-STO-0064` (the store index kept on the medium). Standalone off `main` (`15bbc5a0fe17162a7eaf4b04e6dac292671a235b`) so it can land before `310-UPD-0066`.

### Changes

- `tools/mbuildd/src/release_sign.rs`, `tools/mbuildd/src/builder.rs`: `read_store_layout(work_dir)` extracts `pub const LAYOUT: u16 = <n>;` from `blockstore/src/store.rs` in the built tree (failing the build on a missing/invalid declaration), and `sign_volume` / `publish_volume` write `store <store_layout>` right after `version <version>` (`MC-9.3`, `MC-12.4`).
- `tools/mbuildd/tests/mbuildd_server.rs`, `tests/qemu_smoke.py` (`mbuild_check`), `docs/tools/mbuild.md`, `docs/tools/mbuild_RU.md`: unit/HTTPS tests, QEMU `mbuild` manifest header check, and bilingual guide v1.1 updates.

### Tested (`MC-12.1`, `MC-12.2`)

1. **Local host (`LEG9`, WSL2 Ubuntu, `f8e748a490eb`):**
   - `cargo test --manifest-path tools/mbuildd/Cargo.toml` (6/6 passed in 0.44 s, including `scripts/release.py check`), `tests/request_note_host.rs` (6/6), `tests/mbuild_host.rs` (4/4), `tests/manifest_test.py` (8/8).
2. **`acc-1` (`acc-1_e9f12f8b0550`) through Effector (Ubuntu 22.04, QEMU 8.2.2 from qemu.org, OVMF/AAVMF 2022.02, TCG, `f8e748a490eb`; `703ff29678cc` adds only the text-only issue closure):**
   - `cargo test --manifest-path tools/mbuildd/Cargo.toml` (6/6), `tests/mbuild_host.rs` (4/4), `tests/request_note_host.rs` (6/6): **PASS** (`50 s`);
   - `scripts/ci_local.sh --only host --group "=build (x86)"` (`2631 s`) + `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites mbuild`: **PASS** (`2730 s` total);
   - `ARCH=aarch64 ./02_build.sh` + `python3 scripts/mind_idl.py --check` + `python3 tests/qemu_smoke.py --arch aarch64 --suites mbuild`: **PASS** (`2176 s` total).
