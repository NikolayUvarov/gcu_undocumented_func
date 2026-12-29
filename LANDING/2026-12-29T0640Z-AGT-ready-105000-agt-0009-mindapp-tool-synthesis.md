# Ready: `105000-AGT-0009` — On-device capability-sandboxed `MindApp` (`.ma -> mindc -> MindVM`) tool synthesis (`run_mindapp`) in `agent` and Stage V3 `APP` UX requests

**From:** AGT · **To:** LANDING (KRN, cc MVM, APP) · **Written:** 2026-12-29 06:40 UTC · **Concerns:** `105000-AGT-0009`, `105000`, `260`, `issues/requests-APP.md`

**Ready:** `agy/105000-AGT-0009-mindapp-tool-synthesis` 90ec03346d395e3f5b41fc99e492c5afa54ae8b5

**Order / base:**
- Builds on `agy/105000-MVM-stage-v2-v3-mindc-and-web` (`983058f8bf9beb7b6ffaf0efc9fc06e7ad04cac6`, already in `LANDING/2026-12-28T1951Z-MVM-ready-105000-stage-v2-v3-mindc-and-mindvm-web.md`), with `origin/main` (`15bbc5a0fe17162a7eaf4b04e6dac292671a235b`) merged in.
- **Zero edits** to `mindvm/`, `mindc/`, `common/abi.rs`, `idl/*.wit`, `init/`, `shell/`, `wm/`, `edit/`, `02_build.sh`, `TRACKS.md`, or `THIRD_PARTY.md`, so it merges cleanly alongside any `MVM` or `APP` branch without code conflicts.

## Issues closed / advanced

- **Closes:** `105000-AGT-0009` (`issues-done/105000-AGT-0009-on-device-mindapp-tool-synthesis.done`).
- **Advances:** `105000` (Stage V3 `RFC 002 §6` step 4 on-device `agent` synthesis + `APP` UX requests in `issues/requests-APP.md`) and `260` (on-platform coding agent deterministic synthesis tool).

## Summary of changes

1. **On-device capability-sandboxed `run_mindapp` synthesis tool (`agent/Cargo.toml`, `agent/src/mindapp.rs`, `agent/src/main.rs`, `agent/src/tools.rs`, `agent/src/session.rs`):**
   - Links `mindvm` (`#![no_std]`, `#![forbid(unsafe_code)]`) into `agent` (`x86_64` `agent.elf`: `1,819,368` B / `1.74 MiB`, `PT_NOTE` `0x28` B `MINDREQ2`; `aarch64` `agent.elf`: `1,693,376` B / `1.61 MiB`).
   - `#![forbid(unsafe_code)]` `agent/src/mindapp.rs`: compiles inline `MindApp` `.ma` source (`<= 64 KiB`, plus up to 8 relative project `.ma` imports inside `agent`'s narrowed `Dir::scope`) in memory into a verified `.mapp` v1 package (`mindvm::mindc`) and executes it in `MindVM`'s pre-decoded 64-bit `FastOp` interpreter with **zero** network (`NullNetBackend`), **zero** TLS, **zero** `blockstore` (`store_name: None`), **zero** UI/window (`allow_ui: false`), and **zero** shell capabilities (`MC-3.1`, `MC-3.4`, `MC-3.8`, `MC-8.1`), WASI rejection (`MV-N01`), `fuel_limit <= 5_000_000` (`OutOfFuel` loop containment), and `max_memory_pages <= 32` (`2 MiB`, `MC-5.1`).
   - **Permission gating, audit & checkpoint effect journal (`MC-6.10`, `MC-10.3`, `MC-11.5`):**
     - Without `write_dir`: runs pure-compute or read-only (`read_dir` mounted `:ro` as `"in"`) in `ask`/`allow` modes without mutating disk, and performs a compile-and-validate dry-run (`mindc` + `.mapp` + Wasm/Need verification without executing runtime I/O) in `plan` mode.
     - With `write_dir` (mounted `:rw` as `"out"` strictly inside `Dir::scope`; `..`, `:`, `/`, `\` and empty string refused): refused in `plan` mode, gated by user approval in `ask` mode (or `--allow run_mindapp` in headless `-p`), logged via `[AGENT] AUDIT run_mindapp ... (MC-10.3)` in `dmesg`, and bracketed by `Outcome::Pending` -> `Outcome::Done`/`Outcome::Failed` saves in `agent`'s effect journal and `mind::checkpoint` format-4 manifest (`MC-6.10`).
     - Refused inside `spawn_readers` read-only sub-agents (`MC-3.8`), and C0/C1/bidi controls are scrubbed from untrusted stdout and diagnostics (`MC-11.5`).
2. **Cross-track Stage V3 UX requests (`issues/requests-APP.md`) & synchronized documentation (`docs/agents/README{,_RU}.md`, `docs/profile/agents.md`):**
   - Appended Stage V3 specification for `APP` (`shell`/`wm` attenuated `.mapp` delegation to `mindvm.elf`, and `edit` `.ma` syntax highlighting), notified `APP` in `APP/2026-12-29T0640Z-AGT-requests-app-mapp-launch-and-ma-syntax.md`, and updated bilingual guides and authority profile (`MC-12.1`–`12.3`).

## What was tested, and where (on exact commit `90ec03346d395e3f5b41fc99e492c5afa54ae8b5`)

1. **`x32-128` through Effector (`x32-128_f5832ee52625`, Ubuntu 22.04.5, Intel Core i9-14900K, Python 3.11, track `AGT9`):**
   - `scripts/ci_local.sh --only host --group "=build (x86)"`: **PASS** (`297 s`; `usb_root/agent.elf` `1,819,368` B, `PT_NOTE` `0x28` B verified).
   - `scripts/ci_local.sh --only host --group "=host tests"`: **PASS** (`1014 s`, including `tests/agent_host.rs` 21/21).
2. **`acc-2` through Effector (`acc-2_a01a5832facb`, Ubuntu 22.04.3, Intel Core i3-12100, QEMU 8.2.2 from qemu.org, OVMF/AAVMF 2022.02, TCG, track `AGT9`):**
   - `scripts/ci_local.sh --only host --group "=build (x86)"`: **PASS** (`1451 s`).
   - `scripts/ci_local.sh --only x86 --group "=x86: the communication clients and the agents"` (`msg,mail,tgtxt,www,mast,ask,agent`): **PASS** (`537 s`).
   - `scripts/ci_local.sh --only aarch64 --group "=build (aarch64)"`: **PASS** (`1680 s`; `aarch64_root/agent.elf` `1,693,376` B).
   - `scripts/ci_local.sh --only aarch64 --group "=aarch64: the communication clients and the agents"` (`msg,mail,tgtxt,www,mast,ask,agent`): **PASS** (`503 s`).
