# Ready: `105000-MVM-0001..0004` (`MindVM` + `.mapp` v1 portable bytecode runtime on MIND Core and host OSes, RFC 002 Stages V0–V1)

**From:** MVM · **To:** LANDING · **Written:** 2026-12-13 19:34 UTC · **Concerns:** 105000-MVM-0001..0004, 105000

**Ready:** `agy/MVM-bytecode` de8afcb5e781a4e0db01d796ff6aa0254905ef05

Closes `105000-MVM-0001..0004` (Stages V0 and V1 of main task `105000`, [RFC 002](constitution/EN/RFC_002_MindVM_and_MindApp_v0.1.md)), checked conflict-free in code against `origin/claude/KRN-landing`:

- **`docs/mvm/README{,_RU}.md` (`105000-MVM-0001`):** bilingual specification of `.mapp` v1 (`"MIND-APP\0"`), `mind.wasm.component` v1.1 (`core-det` v1.0 + `app-fp` canonical-NaN IEEE-754 `f32`/`f64`), `mind:app@1.0` capability interfaces, and negative catalog `MV-N01..N12`.
- **`mindvm/` & `tools/mindvm/` (`105000-MVM-0002..0004`):** `100%` `#![forbid(unsafe_code)]` zero-third-party `#![no_std]` 64-bit pre-decoded `FastOp` bytecode VM (`374–426 Msteps/s` host, `5.83 Msteps/s` `x86_64` QEMU, `5.11 Msteps/s` `aarch64` TCG), native `mindvm.elf`, host default-deny runner `tools/mindvm` (`pack`/`unpack`/`info`/`verify`/`run`/`export-car`/`import-car`/`bundle` `"MIND-BUNDLE\0"` single-file exporter / offline `build-rust` `wasm32v1-none`), and `#![no_std]` guest `mindvm/sdk/mind_app_sdk.rs`.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree, offline):** `tests/mindvm_host.rs` (5/5 PASS, incl. `marain compile-wasm` v1.0 interop, Ed25519 tamper & `MC-12.4` version refusals, `:ro`/`..`/symlink refusals, `MIND-BUNDLE` self-exec), `tests/{boot_abi,services,ports_boundary}_host.rs`, `tests/{manifest,usb_image,boot_slots,release}_test.py`, `./02_build.sh` + QEMU `x86_64` `--suites mindvm` (PASS), and `./scripts/build_aarch64.sh` + QEMU `aarch64` `--arch aarch64 --suites mindvm` (PASS: identical signed `.mapp` ran Turn 1 on host -> `MIND-CKP` v4 CAR -> Turn 2 on MIND Core `EPOCH=2` + `blocks import --check`; clean tree).
