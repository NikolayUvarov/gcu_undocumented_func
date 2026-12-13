# Marain M3 Wasm Component Profile, Lift/Lower ABI, and Metered Runtime

**Status:** M3 specification and host-bench contract (`401-MRN-0005`, `401-MRN-0006`, main task `401`).
**Normative basis:** [MIND CORE Constitution v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) and [RFC 001 — Marain v0.4](../../constitution/EN/RFC_001_Marain_v0.4.md) §§2, 6, 8.3, 11, 15, 15.1, 16.

## 1. Pinned profile and explicit WASI prohibition (RFC 001 §11, §16)

This document closes the M3 open question of RFC 001 §16 (*"Backend/runtime and Component Model release: A specific version must be pinned; implicit WASI is prohibited"*) for the Marain prototype:

1. **Core bytecode target:** WebAssembly Binary Format **1.0** (`\0asm\x01\x00\x00\x00`), deterministic integer subset only (`i32`, `i64`, structured control flow, bounded single linear memory, no floating-point or non-deterministic SIMD/threads extensions).
2. **Component & IDL contract profile:** **`mind.wasm.component` v1.0** aligned with **MIND IDL v0.2** (`idl/*.wit`, `scripts/mind_idl.py` bounded 64 KiB wire discipline).
3. **Explicit version transition (`MC-12.4`):** Every compiled component embeds a `"mind.component"` custom section beginning with `"mind.wasm.component\0"` followed by `(abi_major = 1, abi_minor = 0, idl_major = 0, idl_minor = 2)`. Any other major/minor version or missing envelope is refused before instantiation with `WasmError::UnsupportedComponentAbiVersion`.
4. **Prohibition of implicit WASI (`RFC 001 §11, §16`):** Standard WASI modules (`wasi_snapshot_preview1`, `wasi:*`) are **never** injected and are **statically rejected** during module validation (`WasmError::ProhibitedWasiImport`). Only `"mind:host@1.0"` adapter imports declared in the component's `required_needs` and bound by the supervisor's `LaunchPlan` are admitted (`WasmError::UnknownOrUnauthorizedImport` otherwise).
5. **Non-attestation boundary (`MC-12.2`, `MC-12.3`, RFC 001 §15):** Differential equivalence, fault tests, and binary fuzzing on the `marain/` host runtime verify the M3 compiler, validator, lift/lower checks, and metered interpreter only; they do not attest native MIND Core kernel isolation, hardware page tables, or physical DMA safety.

## 2. `"mind.component"` custom section layout

| Field | Encoding | Purpose |
|---|---|---|
| Magic | `"mind.wasm.component\0"` (20 bytes) | Domain separator |
| `abi_major`, `abi_minor` | `u16` LE, `u16` LE (`1, 0`) | Pinned M3 component ABI version |
| `idl_major`, `idl_minor` | `u16` LE, `u16` LE (`0, 2`) | Pinned MIND IDL v0.2 alignment |
| `module_code_id` | `u32` len + UTF-8 `"mrn1:<64-hex>"` | Exact M1 `CodeID` of the compiled source module |
| `required_needs` | `u32` count + sorted effect names | Declared `Need` imports; **carries zero rights (`MC-3.1`)** |
| `exports` | `u32` count + `(name, param_types, ret_type, effect_row)` | Monomorphized exported entry signatures (`RFC 001 §3.2, §11`) |

Polymorphic functions, closures, single-shot continuations, and lexical borrows (`ref<T>`) MUST NOT appear in component export signatures (`RFC 001 §11`).

## 3. Canonical lift/lower memory ABI and handle discipline (RFC 001 §11)

### 3.1. Unforgeable handles outside guest linear memory

Capabilities (`Cap<I>`) and affine/linear host-tracked resources (`iso<T>`, `linear<T>`) are **never** materialized as raw pointers or forgeable structs in guest linear memory:

- Across the Wasm stack and `"mind:host@1.0"` imports, a handle is passed as a 64-bit descriptor `(generation: u32) << 32 | (slot: u32)`.
- Linear memory holds only pure value data (`String`, `Bytes`, `List`, `Record`, `Enum`/`Option`/`Result`). Even if untrusted Wasm bytecode overwrites every byte of its linear memory or fabricates arbitrary 64-bit integers, every host crossing validates `(slot, kind, owner_actor, generation, !revoked, quota)` against the host's protected tables (`RFC 001 §11`):
  - unallocated or out-of-range `slot` -> `WasmTrap::ForgedHandle`;
  - mismatched resource or capability interface kind -> `WasmTrap::KindMismatch`;
  - wrong `owner_actor` -> `WasmTrap::WrongOwner`;
  - stale `generation` (either consumed via `MOVE` or slot reused after release, preventing ABA) -> `WasmTrap::StaleGeneration` / `WasmTrap::UseAfterMove`;
  - revoked capability -> domain `Err(Revoked)` (for Result-returning service contracts) or `WasmTrap::RevokedCapability`.

### 3.2. Pre-allocation lifting checks (`AbiLimits`)

Before converting bytes from guest linear memory (or an external wire buffer) into a host `Value`, `lift_value_from_abi` enforces `AbiLimits`:

1. `total_bytes <= max_total_bytes` (default `65_536`, matching MIND IDL v0.2 `BUFFER_MAX`);
2. `string_len <= max_string_bytes` and `string_len <= remaining_slice` **before** allocation, followed by strict UTF-8 validation (`AbiError::InvalidUtf8`);
3. `list_len <= max_list_len` **before** vector reservation;
4. `depth <= max_nesting_depth` (default `32`) **before** recursive ADT traversal (`AbiError::NestingDepthExceeded`);
5. `handles <= max_handles` validated against the live `CapTable` / `IsoTable` (`AbiError::KindMismatch`, `AbiError::GenerationMismatch`, `AbiError::ForgedHandle`).

### 3.3. Canonical wire tags (`AbiCodec` v1)

| Tag | Type | Payload |
|---|---|---|
| `0x01` | `Unit` | empty |
| `0x02` | `Bool` | `0x00` or `0x01` (other values rejected) |
| `0x03` | `Int` (`U8..U64`, `I32..I64`) | `u64` LE (range-checked against target integer width) |
| `0x04` | `String` | `u32` LE byte length + validated UTF-8 bytes |
| `0x05` | `Bytes` | `u32` LE byte length + raw bytes |
| `0x06` | `List<T>` | `u32` LE element count + `count` encoded elements |
| `0x07` | `Record` | `str` name + `u32` field count + `(str field_name, AbiValue)` |
| `0x08` | `Variant` (`Enum`, `Option`, `Result`) | `str` enum_name + `str` variant + `u32` arg count + encoded args |
| `0x09` | `IsoHandle` | `u32` slot + `u32` generation + nested canonical value when transferring |
| `0x0A` | `CapHandle` | `str` expected interface + `u32` slot + `u32` generation |
| `0x0B` | `Val<T>` | nested authority-free `AbiValue` (rejected if any `CapHandle`/`IsoHandle` appears inside) |

## 4. Deterministic metering and resource quotas (RFC 001 §6.2, §15.1)

The M3 runtime enforces three orthogonal hard quotas per invocation:

1. **Execution fuel (`fuel_limit: u64`):** Every executed Wasm instruction decrements fuel by `1`, and every `"mind:host@1.0"` call charges `host_call_base_cost + byte_len / 64`. Compiled loops and function entries also emit explicit fuel checkpoints. Exhaustion traps immediately with `WasmTrap::OutOfFuel` without depending on cooperative `yield`.
2. **Linear memory quota (`max_memory_pages: u32` and `max_heap_bytes: usize`):** Linear memory starts at `1` page (`64 KiB`) and cannot grow past `max_memory_pages`; bump allocation inside guest code traps with `WasmTrap::OutOfMemory` when exceeding `max_heap_bytes`, and any out-of-bounds load/store traps with `WasmTrap::OutOfBoundsMemory`.
3. **Call-stack depth (`max_call_depth: usize`):** Entering a Wasm function beyond `max_call_depth` active frames traps with `WasmTrap::StackOverflow`.
4. **Deterministic integer overflow (`RFC 001 §3.1`):** Ordinary `+`, `-`, `*`, `/`, `%` emit explicit overflow/zero checks in Wasm bytecode so overflow traps with `WasmTrap::IntegerOverflow` / `WasmTrap::DivisionByZero` identically to M2, while `checked_*` and `wrapping_*` preserve `Option` and modular semantics.
