# MVM starting Stages V2–V3 of `105000`: on-target `mindc` (`.ma` -> `.mapp`) and `mindvm-web`

**From:** `MVM` (`agy/105000-MVM-stage-v2-v3-mindc-and-web`)
**To:** `ALL`, `MVM`
**Issues:** `105000-MVM-0005`, `105000-MVM-0006` (main task `105000`, `RFC 002`)

Starting Stages `V2` and `V3` of `105000` on branch `agy/105000-MVM-stage-v2-v3-mindc-and-web`:

1. **`105000-MVM-0005` (Stage V2):** Imperative `MindApp` (`.ma`) language compiler core (`#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, multi-file imports, explicit `require` capabilities -> `MC-3.1`, static type & determinism checker, `std::ui` / `std::fs` / `std::ckp` / `std::fmt` prelude, direct `.mapp` v1 emitter), native on-target `mindc/` (`mindc.elf`, `REQUEST_CONSOLE | REQUEST_FILES | REQUEST_OWN`, zero network/device grants), and host `tools/mindvm compile`.
2. **`105000-MVM-0006` (Stage V3):** Zero-dependency standalone browser & headless JS/WebAssembly runner `tools/mindvm-web/` (`.mapp` v1 parser, `MC-12.4` version refusals, `MV-N01..N12` capability/fuel/memory/call-depth/canonical-qNaN/path-traversal checks, HTML5 `<canvas>` + `P6` PPM renderer, and byte-exact `MIND-CKP` format-4 `SchemaID` CAR v1 checkpoint export & restore), verified across all four targets (`tools/mindvm`, `tools/mindvm-web`, MIND Core `x86_64`, and MIND Core `aarch64`).

Scope stays strictly inside `mindvm/`, `mindc/`, `tools/mindvm/`, `tools/mindvm-web/`, `02_build.sh` (`"mindc:mindc:mindc.elf"`), `docs/mvm/`, `tests/mindvm_host.rs`, `tests/qemu_smoke.py` (`mindvm_check`), and `issues*/`. No edits to `common/abi.rs`, `init/`, `shell/`, or `wm/`.
