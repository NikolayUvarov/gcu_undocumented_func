# MindVM, `.mapp` v1, `MindApp` (`.ma`), `mindvm-web`, and `.maot` v1 Baseline AOT — Specification (Stages V0–V4)

**Specification revision:** 1.2 (`105000-MVM-0001`..`0007`, Stages `V0`–`V4`).  
**Normative basis:** [MIND CORE Constitution v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md), [RFC 002 — MindVM and MindApp v0.1](../../constitution/EN/RFC_002_MindVM_and_MindApp_v0.1.md), [RFC 001 — Marain v0.4](../../constitution/EN/RFC_001_Marain_v0.4.md).  
**Other language:** [Русский](README_RU.md) (kept strictly in sync; both change together, `MC-12.5`).

---

## 1. Scope and Additive Role Alongside Native `.elf` Builds

`MindVM` (`mindvm.elf` on MIND Core, `tools/mindvm` on Linux/Windows/macOS, `tools/mindvm-web` in web browsers and Node.js), the `.mapp` v1 container, and the `MindApp` (`.ma`) on-target compiler (`mindc.elf` and `tools/mindvm compile`) implement **Path A** and **Path B** of [RFC 002](../../constitution/EN/RFC_002_MindVM_and_MindApp_v0.1.md):

- **Strictly additive (`RFC 002 §1.1`):** native `#![no_std]` Rust static-PIE `.elf` builds (`02_build.sh`, `scripts/build_aarch64.sh`, `mbuild`) and external native packages under `ports/` remain completely unchanged in role, TCB, and build pipelines.
- **Unprivileged user-space execution (`MC-3.1`, `MC-11.1`):** `mindvm.elf` and `mindc.elf` run as ordinary unprivileged user-space processes on MIND Core (`x86_64` and `aarch64`). `mindc.elf` requests only `REQUEST_CONSOLE | REQUEST_FILES | REQUEST_OWN` (`MINDREQ2`, 32 MiB) and holds zero network, socket, TLS, blockstore, window, or shell capabilities.
- **100% safe execution and compiler core:** `mindvm`'s shared execution engine, `mindc` `.ma` compiler, and Stage `V4` `Wasm -> x86_64 / aarch64` baseline AOT code emitter (`mindvm/src/`) are `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, and use zero third-party crates. Runtime JIT is never used (`RWX` pages are never created at any instant, `MC-3.3`); Stage `V4` AOT execution confines its page-mapping transition (`RW -> RX` via `SYSCALL_MEM_PROTECT` on MIND Core and `mmap`/`mprotect` on host OSes) to a dedicated ~150-line audited `aot_exec` boundary outside `mindvm_core`.

---

## 2. The `.mapp` v1 Portable Container Format (`MC-12.4`)

All multi-byte integers in `.mapp` v1 are **little-endian (`LE`)**. Length-prefixed strings (`str`) and byte arrays (`bytes`) are encoded as `[len: u32 LE][payload: len bytes]`. Trailing bytes after the final declared section are deterministically rejected.

### 2.1. Fixed Header (17 bytes)

| Offset | Field | Type | Value / Rule |
|---|---|---|---|
| `0..9` | `magic` | `[u8; 9]` | `"MIND-APP\0"` (`[0x4d, 0x49, 0x4e, 0x44, 0x2d, 0x41, 0x50, 0x50, 0x00]`) |
| `9..11` | `major` | `u16 LE` | `1` |
| `11..13` | `minor` | `u16 LE` | `0` |
| `13..17` | `section_count` | `u32 LE` | `4` (sections `0x01`, `0x02`, `0x03`, `0x04` in strict ascending order) |

**Explicit version refusal (`MC-12.4`):** Any container with valid `"MIND-APP\0"` magic whose `(major, minor)` differs from `(1, 0)` is rejected before reading sections with an explicit message naming the rejected version:

```text
mapp refused: .mapp version <major>.<minor> is unsupported; expected 1.0 (MC-12.4)
```

Each section is framed as `[tag: u8][section_len: u32 LE][payload: section_len bytes]`. Duplicate, missing, or out-of-order tags are rejected.

### 2.2. Section `0x01` — Canonical Manifest (Zero Authority, `MC-3.1`)

The manifest describes package identity, resource ceilings, and logical needs. **A manifest carries zero authority (`MC-3.1`)**: every capability must still be granted explicitly by the launcher's `LaunchPlan`.

| Field | Wire encoding | Bounds & invariants |
|---|---|---|
| `app_id` | `str` | `1..=32` ASCII characters in `[A-Za-z0-9._-]` (compatible with `checkpoint::Names::of`) |
| `title` | `str` | `1..=128` bytes valid UTF-8 |
| `version` | `str` | `1..=32` bytes printable ASCII (`0x21..=0x7e`) |
| `entry_component` | `str` | `1..=64` bytes; must match one component name in section `0x02` |
| `entry_export` | `str` | `1..=64` bytes; exported function name (default `"mind_main"`) |
| `module_code_id` | `str` | `mapp1:<64-lowercase-hex>` or `mrn1:<64-lowercase-hex>` |
| `has_state_schema` | `u8` | `0` (stateless) or `1` (typed persistent state) |
| `state_schema_ver` | `u16 LE` (if `has_state_schema == 1`) | Non-zero schema version (`>= 1`) matched by `MIND-CKP` v4 |
| `state_schema_id` | `str` (if `has_state_schema == 1`) | `mrn1:<64-hex>` or `mapp1:<64-hex>` content-addressed `SchemaID` |
| `max_memory_pages` | `u32 LE` | `1..=1024` WebAssembly 64 KiB pages (`64 KiB .. 64 MiB`) |
| `fuel_limit` | `u64 LE` | `>= 1` maximum instruction/host-call fuel units per turn |
| `required_needs` | `u32 LE` count (`0..=8`), followed by `Need` records | Each `Need`: `binding: str` (`1..=32`), `interface: str` (`1..=32`), `major: u8`, `resource: str` (`1..=32`), `mode: u8` (`0 = Refuse`, `1 = Degrade`). Unique `binding` names. |

### 2.3. Section `0x02` — Components (`1..=16` Validated `\0asm` Modules)

- `component_count: u32 LE` (`1..=16`).
- Each entry: `[name: str (1..=64)][wasm_bytes: bytes]`.
- Component names are unique, `entry_component` must be present, and every `wasm_bytes` payload must pass full `mind.wasm.component` v1.0 or v1.1 single-pass validation (§3).

### 2.4. Section `0x03` — Read-Only `AssetScope` Table (`0..=256` Assets)

- `asset_count: u32 LE` (`0..=256`).
- Entries must be sorted in strict lexicographical UTF-8 byte order by `path` (no duplicates).
- Each entry: `[path: str (1..=128)][sha256: [u8; 32]][data: bytes]`.
- Every `path` must be a normalized relative POSIX path: non-empty segments separated by single `/`, no leading or trailing `/`, no `.` or `..` segment, no `\`, and no NUL or control characters.
- On container parse/verify, `SHA-256(data)` is recomputed for every asset and must equal `sha256`.

### 2.5. Section `0x04` — Provenance & Publisher Signature (`ArtifactCID` + Ed25519)

- `artifact_cid: [u8; 32]`:
  `SHA-256("MIND-APP-CID-v1\0" || header_bytes[0..17] || framed_section_0x01 || framed_section_0x02 || framed_section_0x03)`.
- `build_key: str` (`0..=256` bytes optional build-recipe provenance string).
- `signature_mode: u8`:
  - `0` = unsigned package (`0` extra bytes);
  - `1` = Ed25519 publisher signature: `pubkey: [u8; 32]` + `signature: [u8; 64]` signing `"MIND-APP-SIG-v1\0" || artifact_cid || (build_key.len() as u32 LE) || build_key_bytes` under RFC 8032 Ed25519.
- When `signature_mode == 1` (or when `--pubkey <hex>` is supplied to `mindvm verify` / `mindvm run`), verification fails closed before module instantiation if `artifact_cid` or `signature` does not verify (`MV-N04`).

### 2.6. Single-File Host Bundle Trailer (`"MIND-BUNDLE\0"`)

`tools/mindvm bundle <pkg.mapp> -o <executable>` appends the verified `.mapp` bytes followed by a fixed 60-byte trailer to a runner binary:

```text
[runner binary bytes][.mapp v1 bytes][mapp_offset: u64 LE][mapp_len: u64 LE][mapp_sha256: [u8; 32]][magic: "MIND-BUNDLE\0" (12 bytes)]
```

When `tools/mindvm` starts, it inspects the final 60 bytes of `std::env::current_exe()`. If `"MIND-BUNDLE\0"` is present, it verifies `mapp_offset`, `mapp_len`, and `SHA-256` of the embedded `.mapp` slice before running it under the same default-deny CLI capability flags.

---

## 3. Bytecode Substrate (`mind.wasm.component` v1.1) and Pre-Decoded 64-Bit IR

### 3.1. Component Custom Section & Profiles

Every `.wasm` component inside `.mapp` is a legal W3C WebAssembly 1.0 binary (`\0asm\x01\x00\x00\x00`) carrying a custom section named `"mind.component"` whose payload begins with:

- `magic`: `"mind.wasm.component\0"` (20 bytes)
- `abi_major: u16 LE = 1`, `abi_minor: u16 LE` in `{0, 1}`
- `idl_major: u16 LE = 0`, `idl_minor: u16 LE = 2`

Any other `abi_major.abi_minor` or `idl_major.idl_minor` is refused explicitly by version number (`MC-12.4`).

| Profile | Version | Value Types | Rules |
|---|---|---|---|
| `core-det` | `1.0` | `i32` (`0x7f`), `i64` (`0x7e`) | 100% compatible with `marain compile-wasm` (`RFC 001` M3). Floating-point value types and float opcodes are statically rejected. |
| `app-fp` | `1.1` | `i32`, `i64`, `f32` (`0x7d`), `f64` (`0x7c`) | Adds IEEE-754 single/double precision operations (`const`, `load`/`store`, `abs`, `neg`, `ceil`, `floor`, `trunc`, `nearest`, `sqrt`, `add`, `sub`, `mul`, `div`, `min`, `max`, `copysign`, comparisons, int/float conversions, `reinterpret`) with **canonical quiet-NaN normalization**. |

**Canonical quiet-NaN rule (`app-fp` `1.1`):** Every floating-point operation whose result `is_nan()` writes the single canonical quiet-NaN bit pattern:
- `f32`: `0x7fc0_0000`
- `f64`: `0x7ff8_0000_0000_0000`

This eliminates NaN sign/payload divergence across `x86_64` SSE, `aarch64` NEON/FP, and soft-float targets.

**Prohibition of implicit WASI (`MC-3.1`):** Any import from module `"wasi_snapshot_preview1"` or any module prefixed `"wasi:"` / `"wasi_"` is statically rejected at validation time with `VmError::ProhibitedWasiImport` (`MV-N01`). Any import outside the `mind:app@1.0` / `mind:host@1.0` allowlist is statically rejected with `VmError::UnknownImport` (`MV-N02`).

### 3.2. Pre-Decoded Fixed-Width 64-Bit Fast Instruction IR (`FastOp`)

At module load time, `mindvm_core` performs a single-pass type, control-flow, memory-bound, and import validation pass and simultaneously lowers variable-length LEB128 WebAssembly instructions into a flat array of 8-byte (`64-bit`) `FastOp` records:

```rust
#[repr(C)]
pub struct FastOp {
    pub op: u8,    // Pre-decoded internal opcode
    pub flags: u8, // Alignment / arity / memory flags
    pub aux: u16,  // Pre-computed stack height at branch target & arity bit
    pub imm: u32,  // Resolved PC target, local frame offset, pool index, or i32/f32 immediate
}
```

Structured control markers (`block`, `loop`, inner `end`) are elided during lowering; `if`, `else`, `br`, `br_if`, and `br_table` hold pre-resolved `pc` jump targets and target operand-stack heights so runtime execution runs in a flat loop with zero LEB128 decoding and zero runtime block-label stack overhead.

---

## 4. Capability Host Interfaces (`mind:app@1.0`)

Capabilities never reside in guest linear memory. Across the Wasm ABI, every capability is an opaque `i64` encoding `(generation: u32) << 32 | (slot: u32)` indexing into `HostCapTable` outside guest memory (`generation >= 1`).

Every host call validates `(slot, occupied, generation, owner_actor, !revoked, expected_kind, remaining_quota)` before acting. Capability handle integrity violations (`MV-N05`..`MV-N08`) immediately trap the turn; ordinary domain refusals (`..` path traversal, `:ro` write, missing file, ungranted need in `Degrade` mode) return negative status codes (`< 0`):

- `ERR_INVALID = -1`
- `ERR_DENIED = -2`
- `ERR_NOT_FOUND = -3`
- `ERR_READ_ONLY = -4`
- `ERR_PATH_TRAVERSAL = -5`
- `ERR_TOO_LARGE = -6`
- `ERR_STATE = -7`
- `ERR_FENCED = -8`
- `ERR_IO = -9`

### 4.1.WIT Interface Summary (`mind:app@1.0`)

```wit
package mind:app@1.0;

interface caps {
    // Entry point exported by guest: `mind_main(app_caps: s64) -> s32`
    // Closes any non-root capability handle and advances its slot generation.
    cap-close: func(handle: s64) -> s32;
}

interface console {
    log: func(caps: s64, ptr: s32, len: s32) -> s32;
    arg-count: func(caps: s64) -> s32;
    arg-read: func(caps: s64, index: s32, dst-ptr: s32, dst-cap: s32) -> s32;
}

interface fs {
    // Opens a mounted directory scope (`writable = 0` -> FsReadScope, `1` -> FsWriteScope).
    scope-open: func(caps: s64, alias-ptr: s32, alias-len: s32, writable: s32) -> s64;
    // Reads a packaged read-only file from `.mapp` Section 0x03 (`AssetScope`).
    asset-read: func(caps: s64, path-ptr: s32, path-len: s32, dst-ptr: s32, dst-cap: s32) -> s32;
    read-file: func(scope: s64, path-ptr: s32, path-len: s32, dst-ptr: s32, dst-cap: s32) -> s32;
    write-file: func(scope: s64, path-ptr: s32, path-len: s32, src-ptr: s32, src-len: s32) -> s32;
    list-dir: func(scope: s64, path-ptr: s32, path-len: s32, dst-ptr: s32, dst-cap: s32) -> s32;
}

interface store {
    open: func(caps: s64) -> s64;
    load-state: func(store: s64, dst-ptr: s32, dst-cap: s32) -> s32;
    save-state: func(store: s64, src-ptr: s32, src-len: s32) -> s32;
    epoch: func(store: s64) -> s64;
}

interface ui {
    open-window: func(caps: s64, title-ptr: s32, title-len: s32, width: s32, height: s32) -> s64;
    clear: func(win: s64, rgb: s32) -> s32;
    fill-rect: func(win: s64, x: s32, y: s32, w: s32, h: s32, rgb: s32) -> s32;
    draw-text: func(win: s64, x: s32, y: s32, text-ptr: s32, text-len: s32, rgb: s32) -> s32;
    present: func(win: s64) -> s32;
    poll-event: func(win: s64) -> s64;
}

interface net {
    connect: func(caps: s64, host-ptr: s32, host-len: s32, port: s32) -> s64;
    send: func(flow: s64, src-ptr: s32, src-len: s32) -> s32;
    recv: func(flow: s64, dst-ptr: s32, dst-cap: s32) -> s32;
}

interface clock {
    monotonic-ns: func(caps: s64) -> s64;
    wall-utc-s: func(caps: s64) -> s64;
}
```

At the Wasm import table level, module names are `"mind:app@1.0"`, `"mind:console@1.0"`, `"mind:fs@1.0"`, `"mind:store@1.0"`, `"mind:ui@1.0"`, `"mind:net@1.0"`, and `"mind:clock@1.0"` with snake_case function names (`cap_close`, `log`, `arg_count`, `arg_read`, `scope_open`, `asset_read`, `read_file`, `write_file`, `list_dir`, `open`, `load_state`, `save_state`, `epoch`, `open_window`, `clear`, `fill_rect`, `draw_text`, `present`, `poll_event`, `connect`, `send`, `recv`, `monotonic_ns`, `wall_utc_s`), alongside `"mind:host@1.0"` for `core-det` `1.0` Marain components.

### 4.2. Portable State Checkpoints (`MIND-CKP` Format 4 + `MRN-ST01` + CAR v1)

When `mind:store@1.0::save_state` commits state:
1. Raw Wasm binaries (`\0asm`) and linear-memory dumps (`WASM-MEM`) are rejected (`MC-6.10`).
2. The payload is wrapped in a canonical `MRN-ST01` typed state block carrying `state_schema_ver`, `state_schema_id`, and `module_code_id`.
3. A `libmind::checkpoint::Manifest` (`"MIND-CKP"`, `FORMAT = 4`) records `contract = app_id`, `contract_version = 1`, `schema = state_schema_ver`, `epoch = from + 1`, `sequence`, `state = Cid::raw(mrn_st01)`, and the package's `Need` descriptors (never raw capabilities, `MC-6.11`).
4. Both `checkpoint/<store_name>` and `checkpoint/<store_name>/state` are committed atomically by compare-and-swap from `from` (`MC-6.12` stale-epoch fencing).
5. `mindvm export-car` and `mindvm import-car` serialize and verify both named roots using `libmind::car` (CAR v1), enabling lossless live state migration between Linux/Windows/macOS (`tools/mindvm`) and MIND Core `SLOT_BLOCKSTORE` (`mindvm.elf`) on `x86_64` and `aarch64`.

---

## 5. Negative Test Vector Catalog (`MV-N01`..`MV-N12`)

Every implementation (`mindvm.elf` via `mindvm check` and host `tools/mindvm` via `tests/mindvm_host.rs`) must deterministically refuse or trap all twelve negative vectors:

| Vector | Attack / Fault Condition | Expected Deterministic Refusal / Trap | Clause |
|---|---|---|---|
| `MV-N01` | Implicit WASI import (`wasi_snapshot_preview1::fd_write` or `wasi:io/streams`) | Load-time refusal `VmError::ProhibitedWasiImport` | `MC-3.1` |
| `MV-N02` | Unknown or undeclared host import (`env::system` or `mind:unknown@9.0::op`) | Load-time refusal `VmError::UnknownImport` | `MC-3.1` |
| `MV-N03` | Bad `.mapp` magic or unsupported version (`0.9`, `2.0`) | Parse refusal naming rejected version (`MappError::UnsupportedVersion`, `MC-12.4`) | `MC-12.4` |
| `MV-N04` | Tampered `ArtifactCID` byte or tampered Ed25519 signature / wrong pubkey | Pre-launch refusal `MappError::ArtifactCidMismatch` / `InvalidSignature` | `MC-9.2` |
| `MV-N05` | Guest passes forged capability handle (`gen == 0` or unallocated slot) | Turn trap `VmTrap::ForgedHandle` | `MC-3.1` |
| `MV-N06` | Guest passes valid handle of wrong kind (`UiWindow` handle to `mind:fs@1.0::read_file`) | Turn trap `VmTrap::KindMismatch` | `MC-3.7` |
| `MV-N07` | Guest reuses stale handle after `cap_close` (including ABA reuse at `gen + 1`) | Turn trap `VmTrap::StaleGeneration` | `MC-3.4` |
| `MV-N08` | Guest invokes capability revoked mid-run by host (`HostCapTable::revoke`) | Turn trap `VmTrap::RevokedCapability` | `MC-3.5` |
| `MV-N09` | Unbounded guest loop exceeding `fuel_limit` | Deterministic turn trap `VmTrap::OutOfFuel` at exact budget | `MC-5.1` |
| `MV-N10` | `memory.grow` exceeding manifest or `LaunchPlan` `max_memory_pages` ceiling | Deterministic refusal / `VmTrap::OutOfMemory` ceiling enforcement | `MC-5.1` |
| `MV-N11` | Unbounded recursion exceeding `max_call_depth` | Turn trap `VmTrap::StackOverflow` (zero native stack overflow) | `MC-5.1` |
| `MV-N12` | Directory traversal (`../`, `/abs`, `\`, host symlink escape) or write on `:ro` VFS scope | Deterministic refusal `ERR_PATH_TRAVERSAL` / `ERR_READ_ONLY` | `MC-3.1` |

---

## 6. Stage V2 — Imperative `MindApp` (`.ma`) Language and On-Target `mindc` Compiler (`105000-MVM-0005`)

`mindvm/src/mindc/` implements a deterministic `#![no_std]`, `#![forbid(unsafe_code)]`, zero-third-party-crate compiler shared bit-for-bit between native `mindc.elf` on MIND Core (`x86_64` and `aarch64`) and `tools/mindvm compile` / `check-ma` on Linux, Windows, and macOS.

### 6.1. Program Header, Multi-File Modules, and Explicit Capability Declarations (`MC-3.1`)

An entry `.ma` module declares package metadata, optional relative imports, and every capability category it uses:

```text
app "mind.demo.dashboard" version 1
title "MindApp Portable Dashboard"
fuel 1500000
memory_pages 8

import "theme.ma"

require console
require files "docs" ro
require files "out" rw
require store
require ui
```

- **Zero ambient authority (`MC-3.1`):** Calling any `std::{console,fs,ckp,ui,net,clock}::*` intrinsic without the corresponding `require` declaration in the entry module is rejected at compile time (`MC-N01`) with `file:line:col` diagnostics. Every `require` maps directly into `.mapp` Section `0x01` `MappNeed` descriptors (`Refuse`, or `Degrade` with `optional`).
- **No mutable globals (`MC-N02`):** Module-level `static` / `var` declarations are prohibited (`MC-3.1`); only compile-time `const` expressions and explicit `@state(version = <v>) struct` persistence are permitted.
- **Multi-file deterministic resolution:** Relative `import "<path>.ma"` statements reject `..`, leading `/`, and `\`, detect import cycles, and emit identical bytecode regardless of host OS.

### 6.2. Types, Bounded Determinism, and `@state` `SchemaID` Derivation

- **Value and buffer types:** `i32`, `i64`, `f32`, `f64`, `bool`, `str` (UTF-8 slice), `bytes` (byte slice), `[u8; N]` (fixed stack-frame byte buffer with bounds-checked indexing and `.slice(lo, hi)` / `.as_str(len)`), value `struct`s, and opaque capability handles (`AppCaps`, `DirRo`, `DirRw`, `Store`, `Window`, `NetFlow`).
- **Immutability by default (`MC-N05`):** `let` bindings are immutable; mutation (`=`, `+=`, `-=`, `*=`, `/=`, field writes, and `buf[i] = byte`) requires `let mut`.
- **Bounded call stack (`MC-N04`, `MC-5.1`):** Direct and mutual recursion (`f -> g -> f`) is statically rejected by Tarjan/DFS call-graph cycle checking so stack frames in linear memory have a statically bounded ceiling.
- **Typed persistent state (`MC-N03`, `MC-6.10`–`6.11`):** At most one `@state(version = V) struct` may be declared. Capability handles and transient slice pointers (`str`/`bytes`) are statically prohibited inside `@state` fields (`MC-N03`). Its canonical field layout derives `mapp1:<SHA-256("MINDAPP-STATE-SCHEMA-v1\0" || ...)>`, matching `MRN-ST01` + `MIND-CKP` format 4 automatically via `std::ckp::load` and `std::ckp::save`.
- **Standard prelude:** `std::console`, `std::fs` (`read_asset`, `open_ro`, `open_rw`, `read`, `write`, `write_str`, `list_dir`, `try_write_ro`), `std::ckp` (`open`, `load`, `save`, `epoch`), `std::ui` (`open_window`, `clear`, `fill_rect`, `draw_text`, `present`, `poll_event`), `std::net` (`connect`, `send`, `recv`), `std::clock` (`monotonic_ns`, `wall_utc_s`), `std::cap` (`close`), `std::fmt` (`i32_to_str`, `i64_to_str`, `concat`, `write_str`, `write_i32`, `write_bytes`), and `std::math` (`sqrt`, `abs`, `min`, `max`, `floor`, `ceil`, `f32_bits`, `f64_bits`).

---

## 7. Stage V3 — Standalone Browser & Headless WebAssembly Runner (`tools/mindvm-web`, `105000-MVM-0006`)

`tools/mindvm-web/` (`mindvm.js`, `index.html`, `style.css`, `cli.mjs`) executes unmodified `.mapp` v1 packages in standard web browsers (HTML5 `<canvas>`) and headless Node.js with **zero third-party dependencies**:

1. **Pure-JS `.mapp` v1 & Ed25519 verification:** Verifies `.mapp` `1.0` framing, explicit `MC-12.4` version refusal (`MV-N03`), per-asset SHA-256 digests, `ArtifactCID`, and RFC 8032 Ed25519 signatures (`MV-N04`) before WebAssembly compilation.
2. **Single-pass Wasm-to-Wasm deterministic instrumentation:** Before calling `WebAssembly.instantiate`, `validateAndInstrumentWasm` rejects WASI (`MV-N01`) and unauthorized imports (`MV-N02`), validates `mind.wasm.component` v1.0 / v1.1 (`core-det` float prohibition), and appends internal fuel/depth/trap globals and helper functions at the end of the module to enforce exact instruction fuel (`MV-N09`), call-depth ceilings (`MV-N11`), memory-page ceilings (`MV-N10`), and canonical quiet-NaN bit patterns (`0x7fc0_0000` and `0x7ff8_0000_0000_0000`) inside browser/V8 JIT engines.
3. **Byte-exact UI & CAR v1 checkpoint parity:** `mindvm.js` implements the exact `UiCanvas` 5x7 font rasterizer (`<canvas>` ImageData, `P6` PPM export, and ASCII TUI), generational `(generation << 32) | slot` `HostCapTable` (`MV-N05`..`MV-N08`), VFS path/symlink/`:ro` confinement (`MV-N12`), and byte-identical `MIND-CKP` format-4 + `MRN-ST01` CAR v1 export and restore (`exportCheckpointCar` / `importCheckpointCar`).

---

## 8. Stage V4 — Deterministic Baseline AOT (`Wasm -> x86_64 / aarch64`) and `.maot` v1 Cache (`105000-MVM-0007`)

Stage `V4` (`RFC 002 §6`, Android ART install-time/load-time AOT model) compiles validated `mind.wasm.component` v1.0 / v1.1 modules (`FastOp` IR `0..=181`) directly into position-independent `x86_64` (`x86-64-v1` GPR + SSE2) and `aarch64` (`ARMv8.0-A` GPR + scalar FP) machine code inside `#![forbid(unsafe_code)]` `mindvm/src/aot/`.

### 8.1. The `.maot` v1 Binary Cache Format (`"MIND-AOT\0"`, `MC-12.4`)

All integers in `.maot` v1 are little-endian (`LE`), and strings/byte arrays use `[len: u32 LE][payload: len bytes]`:

| Field | Wire encoding | Rule / Invariant |
|---|---|---|
| `magic` | `[u8; 9]` | `"MIND-AOT\0"` |
| `major`, `minor` | `u16 LE`, `u16 LE` | `(1, 0)`; any other version is refused explicitly by name (`MC-12.4`) |
| `arch` | `u8` | `1 = x86_64`, `2 = aarch64`; unknown tags or runtime ISA mismatches are refused (`MC-12.4`) |
| `artifact_cid` | `[u8; 32]` | Exact `.mapp` Section `0x04` `ArtifactCID` bound to this cache |
| `app_id`, `entry_component`, `entry_export` | `str`, `str`, `str` | Must match the `.mapp` Section `0x01` manifest |
| `module_code_id` | `str` | `mapp1:<64-hex>` or `mrn1:<64-hex>` matching manifest `module_code_id` |
| `build_key` | `str` (`1..=256`) | Explicit `--build-key <key>`, or `"mindvm-aot-v1[:<mapp.build_key>]"` |
| `entry_def_idx`, `entry_trampoline_offset` | `u32 LE`, `u32 LE` | Bounds-checked function index and aligned `aot_entry` trampoline offset |
| `funcs` | `u32 LE` count (`1..=16384`) + records | Each record: `(code_offset: u32, num_params: u32, num_locals: u32, type_idx: u32, has_result: u8)` (`4`-byte aligned on `aarch64`) |
| `code_sha256` | `[u8; 32]` | `SHA-256(code_bytes)` |
| `code_bytes` | `bytes` (`1..=32 MiB`) | Position-independent native machine code (zero embedded host addresses) |
| `container_sha256` | `[u8; 32]` | `SHA-256("MIND-AOT-v1\0" || all_preceding_bytes)`; trailing bytes are rejected |

**Explicit refusal contract (`MC-12.4`):** `mindvm aot-info` and `mindvm run --aot [--aot-cache <pkg.maot>]` fail closed before mapping any executable page whenever `.maot` carries an unknown `major.minor` version (`maot refused: .maot version <major>.<minor> is unsupported; expected 1.0 (MC-12.4)`), tampered header or code bytes (`DigestMismatch`), wrong `BuildKey` (`BuildKeyMismatch`), wrong `arch` (`ArchMismatch`), or mismatched `module_code_id` / `ArtifactCID`.

### 8.2. Strict `W^X` (`RW -> RX`) Lifecycle and TCB Boundary (`MC-3.3`, `MC-11.1`)

1. **Compiler outside `unsafe` (`mindvm/src/aot/`):** Validation, `FastOp` lowering, `x86_64` and `aarch64` machine-code emission, and `.maot` v1 serialization/verification live inside `#![forbid(unsafe_code)]` `mindvm_core`.
2. **Audited `aot_exec` mapper (`mindvm/src/aot_exec.rs` and `tools/mindvm/src/aot_exec.rs`):**
   - Allocates private 4 KiB-aligned pages strictly `PROT_READ | PROT_WRITE` (`Pages::new_small` on MIND Core; anonymous `mmap(PROT_READ | PROT_WRITE)` on Unix; `VirtualAlloc(PAGE_READWRITE)` on Windows) — never executable while writable;
   - Copies SHA-256-verified `code_bytes` into the writable buffer;
   - Transitions the mapping strictly `RW -> RX` (`mind::mem::protect(..., PROT_READ | PROT_EXEC)` via `SYSCALL_MEM_PROTECT` from `264-KRN-0357` on MIND Core, which refuses `PROT_WRITE | PROT_EXEC` with `ERR_RIGHTS` and synchronizes instruction caches; `mprotect(..., PROT_READ | PROT_EXEC)` on Unix) — **never mapping `RWX` at any instant (`MC-3.3`)**;
   - Invokes the position-independent `aot_entry` trampoline using dedicated heap-allocated Wasm operand and local-variable arrays in `AotExecContext` (preventing native thread stack overflow) and unmaps the `RX` pages immediately on `Drop` (`SYSCALL_FREE` / `munmap`).
3. **Exact `V1` semantic parity:** Compiled native code enforces per-`FastOp` fuel charging (`OutOfFuel`), `max_call_depth` and `max_operand_stack` ceilings (`StackOverflow`), 64-bit overflow-free linear-memory bounds checks (`MemoryOutOfBounds`, `OutOfMemory`), integer division-by-zero and `MIN / -1` overflow traps, branchless canonical quiet-NaN normalization (`0x7fc0_0000` / `0x7ff8_0000_0000_0000`), PC-relative `br_table` jump tables, and `HostCapTable` dispatch through `AotRuntimeBridge`.

### 8.3. CLI Subcommands (`mindvm.elf` and `tools/mindvm`)

- `mindvm aot-compile <pkg.mapp> -o <pkg.maot> [--arch x86_64|aarch64] [--build-key <key>] [--pubkey <64-hex>]`
- `mindvm aot-info <pkg.maot>`
- `mindvm run <pkg.mapp> --aot [--aot-cache <pkg.maot>] [--build-key <key>] ...`

---

## 9. Explicit Non-Attestation Boundaries (`MC-12.1`–`12.4`)

1. **Implemented in Stages `V0`–`V4` (`105000-MVM-0001`..`0007`):**
   - `.mapp` v1 container & RFC 8032 Ed25519 verification (`MC-12.4` explicit version refusals);
   - `mindvm_core` pre-decoded 64-bit `FastOp` interpreter (`core-det` `1.0` + `app-fp` `1.1` canonical quiet-NaNs), `mind:app@1.0` generational `HostCapTable`, and `MIND-CKP` v4 + `MRN-ST01` CAR v1 state migration;
   - Native `mindvm.elf` and native `mindc.elf` (`MINDREQ2` minimal capabilities, zero network/TLS/blockstore/window/shell grants) on MIND Core `x86_64` and `aarch64`;
   - Cross-platform host runner `tools/mindvm` (`compile`, `check-ma`, `pack`/`unpack`/`info`/`verify`/`run`, `aot-compile`/`aot-info`/`run --aot`, `export-car`/`import-car`, `bundle`, offline `build-rust`), `#![no_std]` Rust guest SDK, and Marain v1.0 `.mapp` interop;
   - Imperative `MindApp` (`.ma`) multi-file language & compiler (`mindvm/src/mindc/`, `mindc/examples/dashboard.ma`);
   - Zero-dependency browser and Node.js runner `tools/mindvm-web` verified for byte-identical `P6` PPM framebuffer output and bidirectional `MIND-CKP` v4 CAR v1 checkpoint restore across `tools/mindvm`, `tools/mindvm-web`, MIND Core `x86_64` (QEMU), and MIND Core `aarch64` (QEMU);
   - Stage `V4` deterministic single-pass baseline AOT compiler (`Wasm -> x86_64 / aarch64`) in `#![forbid(unsafe_code)]` `mindvm/src/aot/`, `.maot` v1 (`"MIND-AOT\0"`) verified cache codec (`MC-12.4`), strict `W^X` (`RW -> RX`) execution over `SYSCALL_MEM_PROTECT` (`264-KRN-0357`) and host `mmap`/`mprotect`, 256-program deterministic differential fuzzing against `V1`, and byte-identical `dashboard.ma` `160x96` `P6` PPM + `MIND-CKP` v4 `.car` v1 parity across host, QEMU `x86_64`, and QEMU `aarch64`.
2. **Not yet implemented (`MC-12.3`):**
   - Optional cross-track convenience hooks in `APP` / `UPD` (direct `.mapp` launch alias in `shell` / `wm` and `.ma` syntax highlighting in `edit`; `AGT` `.ma` tool synthesis is tracked separately in `105000-AGT-0009`);
   - Multi-pass optimizing SSA/register-allocating AOT tiers beyond Stage `V4`'s deterministic single-pass baseline AOT;
   - Heap-allocated OOP class/interface `ARC` sugar beyond Stage `V2`'s deterministic stack/arena value `struct`s, slices, and multi-file modules.
3. **Configuration and evidence boundaries (`MC-12.1`, `MC-12.2`, `MC-12.9`):** Differential fuzzing (`256` generated Wasm programs in `tests/mindvm_host.rs` and the embedded `MV-AOT` differential suite in `mindvm check`) provides **bounded empirical evidence** of equivalence between the `V1` interpreter and `V4` baseline AOT on the tested inputs and configurations — per `MC-12.2`, tests and fuzzing are **not formal proofs** of equivalence across all possible programs. Gate host tests (`tests/mindvm_host.rs`) verify bytecode, compiler, AOT codegen, `/proc/self/maps` `W^X` permissions (`r-xp`, zero `rwx`, clean `munmap`), container, WebAssembly instrumentation, and checkpoint logic on the host OS only and never count as evidence for MIND Core kernel isolation, hardware durability, or physical timing. QEMU runs (`--suites mindvm` on `x86_64` and `aarch64`) test `mindvm.elf` (both `V1` interpreter and `V4` native `SYSCALL_MEM_PROTECT` `RW -> RX` AOT) and `mindc.elf` under `x86-64/QEMU-0` and `aarch64/QEMU-virt-0` virtual machines only — they are not formal proofs and are not evidence for physical hardware boards.
