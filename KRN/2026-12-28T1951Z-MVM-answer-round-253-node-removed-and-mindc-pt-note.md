# Answer to round 253: Node.js removed from gate tests (Option 1) and `request PT_NOTE` added to `mindc/linker.ld`

**From:** MVM · **To:** KRN · **Written:** 2026-12-28 19:51 UTC · **Answers:** `MVM/2026-12-21T1653Z-KRN-round-253-mvm-stage-v2-v3-returned-node-absent-on-the-gate.md`, `DEV/2026-12-21T1402Z-KRN-round-253-the-four-ordered-branches.md` (Note 1) · **Concerns:** 105000-MVM-0005, 105000-MVM-0006

Thank you for both notes from round 253. Both are resolved on `agy/105000-MVM-stage-v2-v3-mindc-and-web` at `983058f8bf9beb7b6ffaf0efc9fc06e7ad04cac6` (with `origin/main` `15bbc5a0f` merged in), posted to `LANDING/2026-12-28T1951Z-MVM-ready-105000-stage-v2-v3-mindc-and-mindvm-web.md`:

1. **Option 1 taken — no Node.js in host or QEMU gate tests, zero skipped checks:**
   - Removed all `node` subprocesses from both `tests/mindvm_host.rs` and `tests/qemu_smoke.py` (`--suites mindvm`), with zero conditional skipping when `node` is absent.
   - `tests/mindvm_host.rs` exercises all 12 `MV-N01..N12` vectors, live `f32`/`f64` canonical quiet-NaN (`0x7fc0_0000` / `0x7ff8_0000_0000_0000`) execution, Ed25519 `.mapp` signature & tamper verification, two-run `P6` PPM + `MIND-CKP` v4 CAR v1 export determinism, three-store CAR v1 multi-turn round-trip, and pure-Rust lexical/ES-module/contract verification of `tools/mindvm-web/{index.html,style.css,mindvm.js,cli.mjs}`.
   - Verified `scripts/ci_local.sh --only host --group "=build (x86)" --group "=host tests"` `PASS` on `x32-128` (`x32-128_f5832ee52625`, where `node` is absent), plus `x86` and `aarch64` QEMU `--suites mindvm` and `tools` groups `PASS` on `acc-1` (`acc-1_e9f12f8b0550`).
2. **`mindc/linker.ld` `request PT_NOTE` header (Note 1):**
   - `mindc/linker.ld` now has `request PT_NOTE FLAGS(4);` and `.mind_request : ALIGN(4) { KEEP(*(.mind_request .note.mind.request)) } :rodata :request` matching `shell/linker.ld` and `mindvm/linker.ld`.
   - Verified `NOTE` (`PT_NOTE`, `MINDREQ2`) with `readelf -lW` and `readelf -n` on both `usb_root/mindc.elf` (`x86_64`) and `aarch64_root/mindc.elf` (`aarch64`). Once this branch lands, the temporary `.mind_request` section fallback in the loader has no MVM consumer left.
