# Marain M5 Persistent State, Checkpoint/Rebind, Schema Migration, and Reproducible AOT Cache

**Status:** M5 specification (`403-MRN-0009`, `403-MRN-0010`, main task `403`).
**Normative basis:** [MIND CORE Constitution v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) (Articles 4, 6.6, 6.10–6.12, 9, 12) and [RFC 001 — Marain v0.4](../../constitution/EN/RFC_001_Marain_v0.4.md) §§8.2–8.3, 9, 10, 15 (M5), 15.1, 16; wire-aligned with [`docs/storage/checkpoints.md`](../../docs/storage/checkpoints.md) (`MIND-CKP` format 4).

## 1. Portable typed state and `SchemaID` (closing RFC 001 §16 line 475)

1. **No raw memory or stack dumps:** An arbitrary dump of Wasm linear memory, the call stack, or a captured continuation is **never** accepted as a portable checkpoint (`RFC 001 §9, §16`).
2. **Content-addressed `SchemaID`:** Every serializable Marain state type $T$ produces a deterministic identifier:
   $$\text{SchemaID}(T) = \texttt{mrn1:}\text{hex}(\text{SHA-256}(\texttt{"marain.schema\textbackslash 0"} \;\|\; \text{encode\_schema\_type}(T)))$$
   where `encode_schema_type(T)` expands nominal records and enums into their canonical structural fields/variants and rejects `Cap<I>`, `iso<U>`, `Linear<U>`, `Endpoint`, `Receiver`, closures, and continuations (`StateError::NonSerializableType`).
3. **Typed state block layout (`MRN-ST01`):**
   - `magic`: `b"MRN-ST01"` (8 bytes)
   - `schema_version`: `u16` LE (mirrored in `MIND-CKP` format-4 `Manifest.schema`)
   - `schema_id`: length-prefixed ASCII `mrn1:<64-hex>`
   - `code_id`: length-prefixed ASCII `mrn1:<64-hex>` of the saving module
   - `value_bytes`: canonical ABI-encoded pure `Value` validated against `AbiLimits` and containing zero capability or affine handles.

## 2. Two-name atomic `MIND-CKP` format-4 checkpoint protocol (closing RFC 001 §16 line 477)

For persistent actor `c`, checkpoints follow MIND Core's exact two-name `MIND-CKP` format-4 wire protocol (`MC-6.10`, `libmind::checkpoint`):

| Item (`MC-6.10`) | Marain M5 contract |
|---|---|
| Store names | `checkpoint/<c>` (`MIND-CKP` format-4 manifest) and `checkpoint/<c>/state` (`MRN-ST01` typed state block), published atomically in one two-name compare-and-swap commit from `expected = epoch` to `epoch + 1`. |
| Consistency point | The atomic two-name `commit`. Power loss after `put(state)` or `put(manifest)` but before `commit` leaves `Head` at `epoch` (`0` torn checkpoints); orphan blocks are collected by retention GC. |
| Acknowledgement | A caller is acknowledged **only** after `commit` returns `epoch + 1`. |
| Needs & rebinding (`MC-6.11`) | Capabilities are never stored. The manifest records `Need { binding, interface, major, resource, mode: Refuse | Degrade }`. On restore, `rebind` evaluates current live supervisor policy and revocations: a right revoked before or during a crash yields `Offer::Refused` after restore (snapshots never resurrect revoked authority). |
| Fencing (`MC-6.12`) | `epoch` equals the store names' version. Any stale instance attempting to save from an older `epoch` fails compare-and-swap with `CheckpointError::Fenced`. Released components (`MIND-RLS` format 2) refuse local restore/save with `CheckpointError::Released(epoch)`. |
| Effect receipts & `Pending` (`MC-6.10`) | Before an external effect begins, its intent (`Effect { id, what, outcome: Pending, key }`) is committed to the checkpoint; after completion, `Done` or `Failed` is committed. On restore, any `Pending` effect blocks blind re-execution (`CheckpointError::PendingEffectRequiresReconcile`): keyed CAS publications reconcile idempotently against target history (`Done`, `NotDone -> Now`, `Failed`, `Unknown`), while unkeyed effects require explicit operator/protocol settlement. |
| Retention & dependencies | Each `Head` retains its last `N` (default `4`) committed versions (`manifest` + `state` CIDs) plus pinned `CodeID`/`SchemaID` artefacts in the dependency store. Restore fails closed with `CheckpointError::IncompleteDependency` if any referenced block or dependency `CodeID` is absent. |

## 3. Verified schema migration (`SchemaID` v1 $\to$ v2)

When restoring a checkpoint saved at `(old_schema_ver, old_schema_id)` into a new actor revision expecting `(new_schema_ver, new_schema_id)`:

1. If `(old_schema_ver, old_schema_id) == (new_schema_ver, new_schema_id)`, the value is type-checked against `new_type` and restored directly.
2. Otherwise, the loader searches registered pure bounded migrators `SchemaMigrator { from_ver, from_schema_id, to_ver, to_schema_id, max_fuel }`. If a matching migrator exists, it transforms the old `Value` into the new schema within `max_fuel` steps and validates the result against `new_type`.
3. If no migrator matches (or `SchemaID` disagrees with the declared version), restore refuses explicitly with `CheckpointError::IncompatibleSchema` (`MC-12.4`, `RFC 001 §9, §16`).

## 4. Reproducible `BuildKey` and AOT/Wasm artifact cache (RFC 001 §8.3, §15.1 `Identity/AOT`)

Build and launch are distinct decisions:

$$\text{BuildKey} = \texttt{mrn1:}\text{hex}\!\left(\text{SHA-256}\!\left(\texttt{"marain.build\textbackslash 0"} \;\|\; \text{canonical}(\text{root\_code\_id}, \text{dep\_closure}, \text{contracts}, \text{compiler\_ver}, \text{abi\_ver}, \text{target\_triple}, \text{opt\_profile}, \text{metering\_profile})\right)\right)$$
$$\text{ArtifactCID} = \texttt{mrn1:}\text{hex}(\text{SHA-256}(\text{wasm\_bytes}))$$

1. **Recipe sensitivity:** Changing `target_triple` (`x86_64-unknown-mind` vs `aarch64-unknown-mind`), runtime/ABI profile, compiler version, optimization/metering profile, or any dependency `CodeID` changes `BuildKey`. Live secrets, wall-clock timestamps, and capabilities never enter `BuildKey`.
2. **Tamper refusal on lookup:** Fetching `BuildKey` recomputes `SHA-256(wasm_bytes) == ArtifactCID`, runs structural Wasm validation (`decode_and_validate_wasm`), and verifies `meta.module_code_id == recipe.root_code_id`. Substituting or mutating bytes under an existing `BuildKey` is rejected with `AotError::ArtifactTampered`.

## 5. Nondeterminism log and replay boundary (RFC 001 §10, §15.1 `Replay`)

`ReplayLog` records external nondeterministic observations `(seq, op_id, effect_label, redacted, recorded_outcome)` without bearer tokens or raw secrets. Under `ReplayCursor`, recorded outcomes are fed deterministically **without** invoking live host/device capabilities (`0` repeated physical actions), and replay halts with an explicit refusal on sequence gaps (`ReplayError::SequenceGap`), redacted inputs (`ReplayError::RedactedEntry`), semantics version mismatch (`ReplayError::ProfileMismatch`), or any unrecorded live effect attempt (`ReplayError::UnrecordedLiveEffect`).

> **Scope & non-attestation (`MC-12.2`, `MC-12.3`, RFC 001 §15):** Host-bench power-loss simulation in `marain/tests/m5_state_migration_and_aot.rs` verifies the M5 protocol, schema migrator, and `BuildKey` cache logic on a simulated block medium; native MIND Core `SLOT_BLOCKSTORE` execution is exercised separately in the M6 pilot (`mrnpilot`).
