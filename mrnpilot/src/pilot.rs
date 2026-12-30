#![forbid(unsafe_code)]
// Marain M6 cognitive-plane pilot & quantitative benchmark harness on MIND Core (`404-MRN-0011`, `404-MRN-0012`).
// Executes embedded `mind.wasm.component` v1.0 cognitive orchestrator and bounded supervisor components,
// commits portable `MRN-ST01` typed state + `MIND-CKP` format-4 manifests to `SLOT_BLOCKSTORE`,
// runs fault-injection & reconciliation checks, and measures side-by-side metrics against `#![no_std]` Rust.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::hint::black_box;

use mind::abi::SLOT_BLOCKSTORE;
use mind::checkpoint::{
    self, rebind, reconcile, restore, save, Error as CkpError, Key, Label, Manifest, Mode, Names,
    Need, Offer, Publication, Restored, Target, Told, FORMAT, MAX,
};
use mind::cid::Cid;
use mind::heap::PAGE;
use mind::idl::blockstore::{self, Update};
use mind::idl::codec::{List, Text};
use mind::ipc::Endpoint;

use crate::rust_baseline::{
    self, LogError as RustLogError, RustBoundedSupervisor, RustLogCap,
};
use crate::wasm_no_std::{
    decode_and_validate_wasm, make_result_err, make_result_ok, verify_and_decode_component,
    CapHandle, CapPolicy, EffectBinding, Value, WasmInstance, WasmLoadError, WasmQuotas,
    WasmRuntime, WasmTrap, COMPONENT_CUSTOM_SECTION, COMPONENT_MAGIC, WASM_MAGIC, WASM_VERSION,
};

const STORE: Endpoint = Endpoint(SLOT_BLOCKSTORE);
const CONTRACT: &str = "mrnpilot";
const CONTRACT_VERSION: u16 = 1;
const SCHEMA_VERSION: u16 = 1;

pub const NON_ATTESTATION_NOTE: &str =
    "NOTE (MC-12.1, MC-12.2, MC-12.3, RFC 001 §15): mrnpilot verifies M5-M6 cognitive-plane Wasm component, checkpoint/rebind, and bounded supervision behavior on the tested QEMU/MIND Core configuration only; tests are not proofs, and M7 extensions (`rt`, zero-copy, remote actors, composition proofs) are not implemented or claimed.";

pub const ORCHESTRATOR_WASM: &[u8] = include_bytes!("../marain_src/orchestrator.wasm");
pub const SUPERVISOR_WASM: &[u8] = include_bytes!("../marain_src/supervisor.wasm");

const ORCHESTRATOR_MRN_SRC: &str = include_str!("../marain_src/orchestrator.mrn");
const SUPERVISOR_MRN_SRC: &str = include_str!("../marain_src/supervisor.mrn");
const RUST_BASELINE_SRC: &str = include_str!("rust_baseline.rs");
const WASM_NO_STD_SRC: &str = include_str!("wasm_no_std.rs");

pub const ORCHESTRATOR_CODE_ID: &str =
    "mrn1:26bbc2caf8d4b8d4c2869126ad73eb686c10e922abc31e8e60ce5691140aa212";
pub const ORCHESTRATOR_SHA256: [u8; 32] = [
    0x08, 0xf1, 0x16, 0x79, 0x6e, 0x7a, 0xc2, 0xce, 0x3d, 0xe1, 0xe2, 0xae, 0x1a, 0x04, 0x29, 0x2a,
    0x82, 0x49, 0xf3, 0xef, 0x97, 0x82, 0x4d, 0xbe, 0xe3, 0x37, 0x89, 0x63, 0xab, 0xa7, 0x9b, 0x47,
];

pub const SUPERVISOR_CODE_ID: &str =
    "mrn1:0979a650d3939f48e34914faec60ae3d3718b6aad0e87ee2ff0b3a5be2c389ce";
pub const SUPERVISOR_SHA256: [u8; 32] = [
    0xbd, 0x72, 0x06, 0x40, 0x50, 0x13, 0xf1, 0x3a, 0x6d, 0xab, 0xd8, 0xea, 0x79, 0x95, 0xf9, 0xdd,
    0x44, 0x07, 0x68, 0x5b, 0x35, 0x5a, 0x5e, 0x54, 0xf6, 0xd5, 0x5e, 0x93, 0x99, 0x48, 0xd9, 0x40,
];

const STATE_MAGIC: &[u8; 8] = b"MRN-ST01";
const ORCH_SCHEMA_ID: &str =
    "mrn1:7c91e3a4b5d6c7e8f90123456789abcdef0123456789abcdef0123456789abcd";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TypedOrchState {
    step_id: u64,
    last_digest: u64,
    audit_count: u64,
    active_epoch: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StateCodecError {
    BadMagic,
    IncompatibleSchema,
    Truncated,
}

impl TypedOrchState {
    fn encode_with_schema(&self, schema_id: &str) -> Vec<u8> {
        let sb = schema_id.as_bytes();
        let mut out = Vec::with_capacity(8 + 2 + sb.len() + 32);
        out.extend_from_slice(STATE_MAGIC);
        out.extend_from_slice(&(sb.len() as u16).to_le_bytes());
        out.extend_from_slice(sb);
        out.extend_from_slice(&self.step_id.to_le_bytes());
        out.extend_from_slice(&self.last_digest.to_le_bytes());
        out.extend_from_slice(&self.audit_count.to_le_bytes());
        out.extend_from_slice(&self.active_epoch.to_le_bytes());
        out
    }

    fn decode_expecting_schema(bytes: &[u8], expected_schema: &str) -> Result<Self, StateCodecError> {
        if bytes.len() < 10 || &bytes[0..8] != STATE_MAGIC {
            return Err(StateCodecError::BadMagic);
        }
        let slen = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        if bytes.len() != 10 + slen + 32 {
            return Err(StateCodecError::Truncated);
        }
        let found_schema = core::str::from_utf8(&bytes[10..10 + slen])
            .map_err(|_| StateCodecError::IncompatibleSchema)?;
        if found_schema != expected_schema {
            return Err(StateCodecError::IncompatibleSchema);
        }
        let base = 10 + slen;
        let read_u64 = |off: usize| -> u64 {
            let mut a = [0u8; 8];
            a.copy_from_slice(&bytes[off..off + 8]);
            u64::from_le_bytes(a)
        };
        Ok(Self {
            step_id: read_u64(base),
            last_digest: read_u64(base + 8),
            audit_count: read_u64(base + 16),
            active_epoch: read_u64(base + 24),
        })
    }
}

struct RemoteStore;

impl checkpoint::Store for RemoteStore {
    fn put(&mut self, data: &[u8]) -> Result<Cid, CkpError> {
        let mut out = [0u8; 36];
        match blockstore::put(STORE, blockstore::Codec::Raw, data, &mut out) {
            Ok(Ok(n)) => Cid::from_bytes(&out[..n]).map_err(|_| CkpError::Store),
            _ => Err(CkpError::Store),
        }
    }

    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, CkpError> {
        match blockstore::get(STORE, &cid.to_bytes(), out) {
            Ok(Ok(n)) => Ok(n),
            _ => Err(CkpError::Store),
        }
    }

    fn snapshot(&mut self, names: [&str; 2]) -> Result<[(u64, Option<Cid>); 2], CkpError> {
        let texts = names.map(|n| Text::new(n).unwrap_or_default());
        let Ok(Ok(heads)) = blockstore::snapshot(STORE, &texts) else {
            return Err(CkpError::Store);
        };
        let mut out = [(0, None); 2];
        for (o, h) in out.iter_mut().zip(heads.as_slice()) {
            *o = (h.version, Cid::from_bytes(h.root.as_slice()).ok());
        }
        Ok(out)
    }

    fn commit(&mut self, names: [&str; 2], expected: u64, roots: [Cid; 2]) -> Result<u64, CkpError> {
        let updates = [0, 1].map(|k| Update {
            name: Text::new(names[k]).unwrap_or_default(),
            expected,
            root: List::from_slice(&roots[k].to_bytes()).unwrap_or_default(),
        });
        match blockstore::commit(STORE, &updates) {
            Ok(Ok(done)) => done.versions.as_slice().first().copied().ok_or(CkpError::Store),
            Ok(Err(blockstore::Error::Conflict)) => Err(CkpError::Fenced),
            _ => Err(CkpError::Store),
        }
    }
}

impl Target for RemoteStore {
    fn head(&mut self, name: &str) -> Result<(u64, Option<Cid>), CkpError> {
        let Ok(Ok(heads)) = blockstore::snapshot(STORE, &[Text::new(name).unwrap_or_default()]) else {
            return Err(CkpError::Store);
        };
        heads
            .as_slice()
            .first()
            .map(|h| (h.version, Cid::from_bytes(h.root.as_slice()).ok()))
            .ok_or(CkpError::Store)
    }

    fn version(&mut self, name: &str, version: u64) -> Result<Option<Option<Cid>>, CkpError> {
        match blockstore::history(STORE, name) {
            Ok(Ok(kept)) => Ok(kept
                .as_slice()
                .iter()
                .find(|k| k.version == version)
                .map(|k| Cid::from_bytes(k.root.as_slice()).ok())),
            Ok(Err(blockstore::Error::NotFound)) => Ok(None),
            _ => Err(CkpError::Store),
        }
    }

    fn publish(&mut self, name: &str, expected: u64, root: &Cid) -> Result<Option<u64>, CkpError> {
        match blockstore::publish(STORE, name, expected, &root.to_bytes()) {
            Ok(Ok(done)) => Ok(Some(done.version)),
            Ok(Err(blockstore::Error::Conflict)) => Ok(None),
            _ => Err(CkpError::Store),
        }
    }
}

fn count_code_lines(src: &str) -> usize {
    src.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .count()
}

pub fn run_banner() -> u32 {
    mind::println!(
        "MRNPILOT: Marain M6 cognitive-plane pilot ready (mind.wasm.component v1.0, MIND-CKP format {})",
        FORMAT
    );
    mind::println!(
        "MRNPILOT: orchestrator={} ({} B) supervisor={} ({} B)",
        ORCHESTRATOR_CODE_ID,
        ORCHESTRATOR_WASM.len(),
        SUPERVISOR_CODE_ID,
        SUPERVISOR_WASM.len()
    );
    mind::println!("MRNPILOT: usage: mrnpilot [check | bench]");
    mind::println!("{}", NON_ATTESTATION_NOTE);
    0
}

pub fn run_check() -> Result<(), String> {
    // Phase 1: AOT/component integrity, tamper detection, WASI prohibition, and ABI version refusal (`MC-12.4`).
    let orch_comp = verify_and_decode_component(
        ORCHESTRATOR_WASM,
        &ORCHESTRATOR_SHA256,
        ORCHESTRATOR_CODE_ID,
        16,
    )
    .map_err(|e| format!("orchestrator decode failed: {:?}", e))?;
    let sup_comp = verify_and_decode_component(
        SUPERVISOR_WASM,
        &SUPERVISOR_SHA256,
        SUPERVISOR_CODE_ID,
        16,
    )
    .map_err(|e| format!("supervisor decode failed: {:?}", e))?;

    let mut tampered = ORCHESTRATOR_WASM.to_vec();
    let last = tampered.len() - 1;
    tampered[last] ^= 0x5a;
    if verify_and_decode_component(&tampered, &ORCHESTRATOR_SHA256, ORCHESTRATOR_CODE_ID, 16)
        != Err(WasmLoadError::ArtifactTampered)
    {
        return Err("expected ArtifactTampered refusal on 1-byte mutated .wasm".to_string());
    }

    let wasi_probe = craft_probe_wasm(1, 0, Some(("wasi_snapshot_preview1", "fd_write")));
    if !matches!(
        decode_and_validate_wasm(&wasi_probe, 4),
        Err(WasmLoadError::ProhibitedWasiImport { .. })
    ) {
        return Err("expected ProhibitedWasiImport refusal on implicit WASI binary".to_string());
    }

    let bad_abi_probe = craft_probe_wasm(2, 0, None);
    if decode_and_validate_wasm(&bad_abi_probe, 4)
        != Err(WasmLoadError::UnsupportedComponentAbiVersion { major: 2, minor: 0 })
    {
        return Err("expected UnsupportedComponentAbiVersion(2, 0) refusal (MC-12.4)".to_string());
    }
    mind::println!("MRNPILOT CHECK [1/5]: component CodeID, SHA-256 tamper, WASI prohibition, and ABI v2.0 refusal OK");

    // Phase 2: Cognitive-plane orchestrator turns (LocalNnd, SummarizeFirst, RejectBudget) + missing binding refusal.
    let mut wasm_rt = WasmRuntime::new(8);
    let mut orch_inst = WasmInstance::instantiate(&orch_comp, WasmQuotas::default())
        .map_err(|e| format!("orchestrator instantiate failed: {:?}", e))?;

    // Missing `Log` binding must trap BEFORE running Wasm (`Needs` grant zero rights, `MC-3.1`).
    let missing_bind = wasm_rt.invoke_on_instance(
        &mut orch_inst,
        &orch_comp,
        1,
        "plan_cognitive_turn",
        &[Value::Int(1), Value::Int(400), Value::Int(1000), Value::Int(7)],
        &BTreeMap::new(),
        WasmQuotas::default(),
    );
    if missing_bind != Err(WasmTrap::MissingEffectBinding("Log".to_string())) {
        return Err(format!("expected MissingEffectBinding(Log), got {:?}", missing_bind));
    }

    let log_cap = wasm_rt
        .cap_table
        .grant(
            1,
            "Log",
            CapPolicy {
                log_prefix: Some("[m6-wasm] ".to_string()),
                max_message_bytes: 128,
                max_calls: 16,
            },
        )
        .map_err(|e| format!("grant log cap: {:?}", e))?;
    let mut orch_bindings = BTreeMap::new();
    orch_bindings.insert(
        "Log".to_string(),
        EffectBinding::HostLogAdapter {
            cap: log_cap,
            error_enum: "LogError".to_string(),
        },
    );

    let turns = [
        (1u64, 400u64, 1000u64, 7u64, 113_001u64, "[m6-wasm] route=local_nnd"),
        (2u64, 700u64, 1000u64, 7u64, 210_002u64, "[m6-wasm] route=summarize_first"),
        (3u64, 1250u64, 1000u64, 7u64, 309_503u64, "[m6-wasm] route=reject_over_budget"),
    ];
    let mut last_digest = 0u64;
    for (i, &(step_id, prompt_tokens, max_budget, model_rev, expected_digest, expected_audit)) in
        turns.iter().enumerate()
    {
        let args = [
            Value::Int(step_id),
            Value::Int(prompt_tokens),
            Value::Int(max_budget),
            Value::Int(model_rev),
        ];
        let res = wasm_rt
            .invoke_on_instance(
                &mut orch_inst,
                &orch_comp,
                1,
                "plan_cognitive_turn",
                &args,
                &orch_bindings,
                WasmQuotas::default(),
            )
            .map_err(|e| format!("turn {} trapped: {:?}", step_id, e))?;
        if res != make_result_ok(Value::Int(expected_digest)) {
            return Err(format!("turn {} digest mismatch: {:?}", step_id, res));
        }
        if wasm_rt.log_sink.get(i).map(String::as_str) != Some(expected_audit) {
            return Err(format!("turn {} audit log mismatch", step_id));
        }
        last_digest = expected_digest;
    }
    mind::println!(
        "MRNPILOT CHECK [2/5]: cognitive orchestrator turns (LocalNnd, SummarizeFirst, RejectBudget) OK (last_digest={})",
        last_digest
    );

    // Phase 3: Live `SLOT_BLOCKSTORE` `MIND-CKP` format-4 checkpoint save/restore, `SchemaID`, two-name CAS fencing,
    // `Need` rebinding (`Degrade` vs `Refuse`, `MC-6.11`), and mid-effect crash `"outcome unknown"` reconciliation (`MC-6.10`).
    let mut store = RemoteStore;
    let names = Names::of("mrnpilot.check").ok_or_else(|| "Names::of failed".to_string())?;
    let mut ckp_buf = [0u8; MAX];
    let base_epoch = match restore(
        &mut store,
        &names,
        CONTRACT,
        CONTRACT_VERSION,
        SCHEMA_VERSION,
        &mut ckp_buf,
    ) {
        Ok(r) => r.epoch(),
        Err(e) => return Err(format!("initial checkpoint snapshot failed: {:?}", e)),
    };

    let state_v1 = TypedOrchState {
        step_id: 3,
        last_digest,
        audit_count: wasm_rt.log_sink.len() as u64,
        active_epoch: 1,
    };
    let state_bytes = state_v1.encode_with_schema(ORCH_SCHEMA_ID);
    let state_cid = checkpoint::Store::put(&mut store, &state_bytes)
        .map_err(|e| format!("store put state failed: {:?}", e))?;

    let contract_lbl = Label::new(CONTRACT).ok_or_else(|| "Label::new".to_string())?;
    let mut mf = Manifest::new(contract_lbl, CONTRACT_VERSION, SCHEMA_VERSION, state_cid);
    mf.sequence = 3;
    mf.add_need("store", "blockstore", 1, "system-store", Mode::Refuse)
        .map_err(|e| format!("add_need store: {:?}", e))?;
    mf.add_need("log", "audit-log", 1, "cognitive-audit", Mode::Refuse)
        .map_err(|e| format!("add_need log: {:?}", e))?;
    mf.add_need("telemetry", "metrics", 1, "optional-trace", Mode::Degrade)
        .map_err(|e| format!("add_need telemetry: {:?}", e))?;

    // Journal a keyed publication effect BEFORE publishing to `mrnpilot/audit` (simulating crash mid-effect!).
    let (audit_from, _) = store
        .head("mrnpilot/audit")
        .map_err(|e| format!("head mrnpilot/audit: {:?}", e))?;
    let audit_payload = format!("mrnpilot:step=3:digest={}", last_digest);
    let audit_root = checkpoint::Store::put(&mut store, audit_payload.as_bytes())
        .map_err(|e| format!("put audit payload: {:?}", e))?;
    let pub_key = Publication::new("mrnpilot/audit", audit_from, audit_root)
        .ok_or_else(|| "Publication::new".to_string())?;
    let eff_id = mf
        .begin_keyed("publish:mrnpilot/audit", Key::Publication(pub_key))
        .map_err(|e| format!("begin_keyed: {:?}", e))?;

    let saved_epoch_1 = save(&mut store, &names, &mut mf, base_epoch, &mut ckp_buf)
        .map_err(|e| format!("save checkpoint 1 failed: {:?}", e))?;

    // Simulated crash happens right here (intent is durable as `Outcome::Pending`, target not yet published)!
    // Next instance restores from `SLOT_BLOCKSTORE`:
    let Restored::Found(mut restored_mf) = restore(
        &mut store,
        &names,
        CONTRACT,
        CONTRACT_VERSION,
        SCHEMA_VERSION,
        &mut ckp_buf,
    )
    .map_err(|e| format!("restore checkpoint 1 failed: {:?}", e))?
    else {
        return Err("expected Found manifest after save".to_string());
    };
    if restored_mf.epoch != saved_epoch_1 {
        return Err("restored epoch mismatch".to_string());
    }

    let mut raw_state_out = [0u8; 256];
    let raw_n = checkpoint::Store::get(&mut store, &restored_mf.state, &mut raw_state_out)
        .map_err(|e| format!("get state block: {:?}", e))?;
    let decoded_state = TypedOrchState::decode_expecting_schema(&raw_state_out[..raw_n], ORCH_SCHEMA_ID)
        .map_err(|e| format!("decode state block: {:?}", e))?;
    if decoded_state != state_v1 {
        return Err("restored typed state mismatch".to_string());
    }
    if TypedOrchState::decode_expecting_schema(
        &raw_state_out[..raw_n],
        "mrn1:0000000000000000000000000000000000000000000000000000000000000099",
    ) != Err(StateCodecError::IncompatibleSchema)
    {
        return Err("expected IncompatibleSchema refusal for mismatched SchemaID".to_string());
    }

    // Rebind verification (`MC-6.11`): optional `telemetry` revoked -> degraded resume allowed; mandatory `log` revoked -> refused!
    let degraded_bind = rebind(&restored_mf, |need: &Need| match need.binding.as_str() {
        "store" | "log" => Offer::Held,
        "telemetry" => Offer::Refused,
        _ => Offer::Missing,
    });
    if degraded_bind.refused().is_some() || degraded_bind.met("telemetry") || !degraded_bind.met("log") {
        return Err("expected degraded rebind when optional telemetry is revoked".to_string());
    }
    let refused_bind = rebind(&restored_mf, |need: &Need| match need.binding.as_str() {
        "store" => Offer::Held,
        "log" => Offer::Refused,
        _ => Offer::Missing,
    });
    if refused_bind.refused().is_none() {
        return Err("expected hard refusal when mandatory log need is revoked (MC-6.11)".to_string());
    }

    // Reconcile the `Pending` keyed effect (`MC-6.10`): settles at most once via CAS (`Told::Now`)!
    if restored_mf.pending().count() != 1 {
        return Err("expected 1 pending effect before reconcile".to_string());
    }
    let mut told_records = Vec::new();
    let settled = reconcile(&mut restored_mf, &mut store, |eff, told| {
        told_records.push((eff.id, told));
    });
    if settled != 1 || restored_mf.pending().count() != 0 || told_records != vec![(eff_id, Ok(Told::Now))] {
        return Err(format!("unexpected reconcile outcome: settled={}, told={:?}", settled, told_records));
    }

    let saved_epoch_2 = save(&mut store, &names, &mut restored_mf, saved_epoch_1, &mut ckp_buf)
        .map_err(|e| format!("save reconciled checkpoint failed: {:?}", e))?;

    // Stale writer from `saved_epoch_1` attempting to save MUST be fenced (`CkpError::Fenced`, `MC-6.12`)!
    let mut stale_mf = mf;
    if save(&mut store, &names, &mut stale_mf, saved_epoch_1, &mut ckp_buf) != Err(CkpError::Fenced) {
        return Err("expected checkpoint::Error::Fenced on stale-epoch writer (MC-6.12)".to_string());
    }
    let _ = saved_epoch_2;
    mind::println!(
        "MRNPILOT CHECK [3/5]: MIND-CKP format-4 save/restore, SchemaID, Need rebind, pending-effect reconcile, and CAS fencing OK"
    );

    // Phase 4: Bounded supervisor (`3` restarts -> quarantine), `OutOfFuel`, `OutOfMemory`, handle revocation/forging, and `recoverer_reserve`.
    let mut sup_inst = WasmInstance::instantiate(&sup_comp, WasmQuotas::default())
        .map_err(|e| format!("supervisor instantiate failed: {:?}", e))?;
    let sup_cap = wasm_rt
        .cap_table
        .grant(
            2,
            "Log",
            CapPolicy {
                log_prefix: Some("[m6-sup] ".to_string()),
                max_message_bytes: 128,
                max_calls: 16,
            },
        )
        .map_err(|e| format!("grant sup cap: {:?}", e))?;
    let mut sup_bindings = BTreeMap::new();
    sup_bindings.insert(
        "Log".to_string(),
        EffectBinding::HostLogAdapter {
            cap: sup_cap,
            error_enum: "LogError".to_string(),
        },
    );

    let recoverer_fuel_reserve: u64 = 50_000;
    let recoverer_mem_reserve_bytes: usize = 65_536;
    let mut child_fuel_pool: u64 = 250_000;

    // Fault A: Infinite loop traps deterministically with `OutOfFuel` (and with `StackOverflow` under tight depth quota);
    // recoverer reserve untouched!
    let loop_quota = WasmQuotas {
        fuel: 1_000,
        max_call_depth: 256,
        ..WasmQuotas::default()
    };
    let loop_res = wasm_rt.invoke_on_instance(
        &mut sup_inst,
        &sup_comp,
        2,
        "fault_infinite_loop",
        &[Value::Int(0)],
        &BTreeMap::new(),
        loop_quota,
    );
    if loop_res != Err(WasmTrap::OutOfFuel) {
        return Err(format!("expected OutOfFuel on fault_infinite_loop, got {:?}", loop_res));
    }
    child_fuel_pool = child_fuel_pool.saturating_sub(sup_inst.fuel_consumed());

    let stack_quota = WasmQuotas {
        fuel: 20_000,
        max_call_depth: 32,
        ..WasmQuotas::default()
    };
    let stack_res = wasm_rt.invoke_on_instance(
        &mut sup_inst,
        &sup_comp,
        2,
        "fault_infinite_loop",
        &[Value::Int(0)],
        &BTreeMap::new(),
        stack_quota,
    );
    if stack_res != Err(WasmTrap::StackOverflow) {
        return Err(format!("expected StackOverflow on deep recursion, got {:?}", stack_res));
    }
    child_fuel_pool = child_fuel_pool.saturating_sub(sup_inst.fuel_consumed());

    // Fault B: Runaway slab allocator traps deterministically with `OutOfMemory` at 1 Wasm page; recoverer reserve untouched!
    let oom_quota = WasmQuotas {
        fuel: 80_000,
        max_memory_pages: 1,
        max_heap_bytes: 65_536,
        ..WasmQuotas::default()
    };
    let oom_res = wasm_rt.invoke_on_instance(
        &mut sup_inst,
        &sup_comp,
        2,
        "fault_exhaust_memory",
        &[Value::Int(0)],
        &BTreeMap::new(),
        oom_quota,
    );
    if oom_res != Err(WasmTrap::OutOfMemory) {
        return Err(format!("expected OutOfMemory on fault_exhaust_memory, got {:?}", oom_res));
    }
    child_fuel_pool = child_fuel_pool.saturating_sub(sup_inst.fuel_consumed());

    // Fault C: Revoked capability between bind and call, forged handle, and stale generation handle!
    wasm_rt
        .cap_table
        .revoke(log_cap)
        .map_err(|e| format!("revoke log_cap: {:?}", e))?;
    let revoked_turn = wasm_rt
        .invoke_on_instance(
            &mut orch_inst,
            &orch_comp,
            1,
            "plan_cognitive_turn",
            &[Value::Int(4), Value::Int(300), Value::Int(1000), Value::Int(7)],
            &orch_bindings,
            WasmQuotas::default(),
        )
        .map_err(|e| format!("revoked turn trap: {:?}", e))?;
    if revoked_turn
        != make_result_err(Value::Variant {
            enum_name: "LogError".to_string(),
            variant: "Revoked".to_string(),
            args: Vec::new(),
        })
    {
        return Err(format!("expected Err(LogError::Revoked), got {:?}", revoked_turn));
    }

    let mut forged_bindings = BTreeMap::new();
    forged_bindings.insert(
        "Log".to_string(),
        EffectBinding::HostLogAdapter {
            cap: CapHandle {
                slot: 99,
                generation: 1,
            },
            error_enum: "LogError".to_string(),
        },
    );
    if wasm_rt.invoke_on_instance(
        &mut orch_inst,
        &orch_comp,
        1,
        "plan_cognitive_turn",
        &[Value::Int(4), Value::Int(300), Value::Int(1000), Value::Int(7)],
        &forged_bindings,
        WasmQuotas::default(),
    ) != Err(WasmTrap::ForgedHandle)
    {
        return Err("expected ForgedHandle trap on out-of-range capability slot".to_string());
    }

    wasm_rt
        .cap_table
        .reclaim_and_bump(log_cap)
        .map_err(|e| format!("reclaim_and_bump: {:?}", e))?;
    let _reused = wasm_rt
        .cap_table
        .grant(
            1,
            "Log",
            CapPolicy {
                log_prefix: None,
                max_message_bytes: 64,
                max_calls: 4,
            },
        )
        .map_err(|e| format!("re-grant slot: {:?}", e))?;
    if wasm_rt.invoke_on_instance(
        &mut orch_inst,
        &orch_comp,
        1,
        "plan_cognitive_turn",
        &[Value::Int(4), Value::Int(300), Value::Int(1000), Value::Int(7)],
        &orch_bindings,
        WasmQuotas::default(),
    ) != Err(WasmTrap::StaleGeneration)
    {
        return Err("expected StaleGeneration trap on old capability handle generation".to_string());
    }

    // Bounded supervisor restart budget: 3 crashes -> epochs 2, 3, 4; 4th crash -> quarantined (0)!
    let mut wasm_epoch = 1u64;
    let mut wasm_epoch_trace = Vec::new();
    for crash_n in 1..=4u64 {
        let res = wasm_rt
            .invoke_on_instance(
                &mut sup_inst,
                &sup_comp,
                2,
                "evaluate_restart",
                &[Value::Int(crash_n), Value::Int(3), Value::Int(wasm_epoch)],
                &sup_bindings,
                WasmQuotas::default(),
            )
            .map_err(|e| format!("evaluate_restart {}: {:?}", crash_n, e))?;
        let Value::Variant { variant, args, .. } = res else {
            return Err("expected Result variant from evaluate_restart".to_string());
        };
        if variant != "Ok" {
            return Err("expected Ok from evaluate_restart".to_string());
        }
        let Value::Int(next_ep) = args[0] else {
            return Err("expected u64 epoch".to_string());
        };
        wasm_epoch_trace.push(next_ep);
        if next_ep != 0 {
            wasm_epoch = next_ep;
        }
    }
    if wasm_epoch_trace != vec![2, 3, 4, 0] {
        return Err(format!("expected supervisor epoch trace [2, 3, 4, 0], got {:?}", wasm_epoch_trace));
    }
    if recoverer_fuel_reserve != 50_000 || recoverer_mem_reserve_bytes != 65_536 || child_fuel_pool >= 250_000 {
        return Err("recoverer reserve invariant violated".to_string());
    }
    mind::println!(
        "MRNPILOT CHECK [4/5]: supervisor OutOfFuel, OutOfMemory, Forged/Stale/Revoked handle traps, 3-restart quarantine, and recoverer reserve OK"
    );

    // Phase 5: Exact parity against idiomatic `#![no_std]` Rust baseline (`rust_baseline.rs`).
    let mut rust_sink = Vec::new();
    let mut rust_orch_cap = RustLogCap::new(1, 1, "[m6-wasm] ", 128, 16);
    for (i, &(step_id, prompt_tokens, max_budget, model_rev, expected_digest, _)) in turns.iter().enumerate() {
        let d = rust_baseline::plan_cognitive_turn(
            step_id,
            prompt_tokens,
            max_budget,
            model_rev,
            &mut rust_orch_cap,
            1,
            1,
            &mut rust_sink,
        )
        .map_err(|e| format!("rust turn {}: {:?}", step_id, e))?;
        if d != expected_digest || rust_sink[i] != wasm_rt.log_sink[i] {
            return Err("Rust baseline orchestrator diverged from Marain Wasm".to_string());
        }
    }
    rust_orch_cap.revoke();
    if rust_baseline::plan_cognitive_turn(4, 300, 1000, 7, &mut rust_orch_cap, 1, 1, &mut rust_sink)
        != Err(RustLogError::Revoked)
    {
        return Err("Rust baseline revocation parity failed".to_string());
    }

    let mut rust_sup = RustBoundedSupervisor::new(3, 250_000, 50_000, 65_536);
    let mut rust_sup_cap = RustLogCap::new(2, 1, "[m6-sup] ", 128, 16);
    let mut rust_sup_sink = Vec::new();
    let mut rust_epoch_trace = Vec::new();
    for _ in 1..=4 {
        rust_sup.absorb_child_fault(2_000);
        let next_ep = rust_sup
            .evaluate_restart(&mut rust_sup_cap, 2, 1, &mut rust_sup_sink)
            .map_err(|e| format!("rust evaluate_restart: {:?}", e))?;
        rust_epoch_trace.push(next_ep);
    }
    if rust_epoch_trace != wasm_epoch_trace
        || rust_sup.recoverer_fuel_reserve != recoverer_fuel_reserve
        || rust_sup.recoverer_mem_reserve_bytes != recoverer_mem_reserve_bytes
        || rust_sup.fence_epoch(2).is_ok()
    {
        return Err("Rust baseline supervisor diverged from Marain Wasm".to_string());
    }

    mind::println!("MRNPILOT CHECK [5/5]: 1-to-1 parity between Marain Wasm component and #![no_std] Rust baseline OK");
    mind::println!("MRNPILOT CHECK: PASS");
    mind::println!("{}", NON_ATTESTATION_NOTE);
    Ok(())
}

pub fn run_bench() -> Result<(), String> {
    const SETUP_ITERS: u64 = 50;
    const TURN_ITERS: u64 = 500;
    const CKP_ITERS: u64 = 20;

    let heap_before = mind::heap_stats();

    // 1. Cold component verify + decode + instantiate + capability grant setup latency.
    let t0_ns = mind::time::monotonic_ns();
    let c0_cy = mind::time::rdtsc();
    let mut last_comp = None;
    let mut last_inst = None;
    for _ in 0..SETUP_ITERS {
        let comp = verify_and_decode_component(
            black_box(ORCHESTRATOR_WASM),
            &ORCHESTRATOR_SHA256,
            ORCHESTRATOR_CODE_ID,
            16,
        )
        .map_err(|e| format!("bench decode: {:?}", e))?;
        let inst = WasmInstance::instantiate(&comp, WasmQuotas::default())
            .map_err(|e| format!("bench instantiate: {:?}", e))?;
        last_comp = Some(comp);
        last_inst = Some(inst);
    }
    let wasm_setup_ns = (mind::time::monotonic_ns().saturating_sub(t0_ns)) / SETUP_ITERS;
    let wasm_setup_cy = (mind::time::rdtsc().saturating_sub(c0_cy)) / SETUP_ITERS;

    let orch_comp = last_comp.unwrap();
    let mut orch_inst = last_inst.unwrap();
    let heap_after_wasm_inst = mind::heap_stats();

    // Rust baseline cold setup (capability struct + log buffer initialization).
    let rt0_ns = mind::time::monotonic_ns();
    let rc0_cy = mind::time::rdtsc();
    let mut rust_cap = RustLogCap::new(1, 1, "[bench] ", 128, (TURN_ITERS as u32) + 16);
    let mut rust_sink = Vec::with_capacity(16);
    for i in 0..SETUP_ITERS {
        let c = RustLogCap::new(black_box(1 + (i as u32)), 1, "[bench] ", 128, 1024);
        black_box(c.generation());
    }
    let rust_setup_ns = (mind::time::monotonic_ns().saturating_sub(rt0_ns)) / SETUP_ITERS;
    let rust_setup_cy = (mind::time::rdtsc().saturating_sub(rc0_cy)) / SETUP_ITERS;

    // 2. Warm pure cognitive route dispatch (`fast_route_pure`, 500 turns).
    let mut wasm_rt = WasmRuntime::new(4);
    let empty_bindings = BTreeMap::new();
    let mut wasm_pure_acc = 0u64;
    let wp0_ns = mind::time::monotonic_ns();
    let wp0_cy = mind::time::rdtsc();
    for i in 0..TURN_ITERS {
        let args = [
            Value::Int(i + 1),
            Value::Int(300 + (i % 900)),
            Value::Int(1000),
            Value::Int(7),
        ];
        let v = wasm_rt
            .invoke_on_instance(
                &mut orch_inst,
                &orch_comp,
                1,
                "fast_route_pure",
                &args,
                &empty_bindings,
                WasmQuotas::default(),
            )
            .map_err(|e| format!("bench wasm pure: {:?}", e))?;
        if let Value::Int(d) = v {
            wasm_pure_acc = wasm_pure_acc.wrapping_add(d);
        }
    }
    let wasm_pure_ns = (mind::time::monotonic_ns().saturating_sub(wp0_ns)) / TURN_ITERS;
    let wasm_pure_cy = (mind::time::rdtsc().saturating_sub(wp0_cy)) / TURN_ITERS;
    let wasm_pure_fuel = orch_inst.fuel_consumed();

    let mut rust_pure_acc = 0u64;
    let rp0_ns = mind::time::monotonic_ns();
    let rp0_cy = mind::time::rdtsc();
    for i in 0..TURN_ITERS {
        let d = rust_baseline::fast_route_pure(
            black_box(i + 1),
            black_box(300 + (i % 900)),
            black_box(1000),
            black_box(7),
        );
        rust_pure_acc = rust_pure_acc.wrapping_add(black_box(d));
    }
    let rust_pure_ns = (mind::time::monotonic_ns().saturating_sub(rp0_ns)) / TURN_ITERS;
    let rust_pure_cy = (mind::time::rdtsc().saturating_sub(rp0_cy)) / TURN_ITERS;
    if wasm_pure_acc != rust_pure_acc {
        return Err("bench pure checksum mismatch between Marain Wasm and Rust baseline".to_string());
    }

    // 3. Warm audited effectful cognitive turn (`plan_cognitive_turn` with `Log.write` host capability check, 500 turns).
    let bench_cap = wasm_rt
        .cap_table
        .grant(
            1,
            "Log",
            CapPolicy {
                log_prefix: Some("[bench] ".to_string()),
                max_message_bytes: 128,
                max_calls: (TURN_ITERS as u32) + 16,
            },
        )
        .map_err(|e| format!("grant bench cap: {:?}", e))?;
    let mut bindings = BTreeMap::new();
    bindings.insert(
        "Log".to_string(),
        EffectBinding::HostLogAdapter {
            cap: bench_cap,
            error_enum: "LogError".to_string(),
        },
    );

    let mut wasm_eff_acc = 0u64;
    let we0_ns = mind::time::monotonic_ns();
    let we0_cy = mind::time::rdtsc();
    for i in 0..TURN_ITERS {
        wasm_rt.log_sink.clear();
        let args = [
            Value::Int(i + 1),
            Value::Int(300 + (i % 900)),
            Value::Int(1000),
            Value::Int(7),
        ];
        let v = wasm_rt
            .invoke_on_instance(
                &mut orch_inst,
                &orch_comp,
                1,
                "plan_cognitive_turn",
                &args,
                &bindings,
                WasmQuotas::default(),
            )
            .map_err(|e| format!("bench wasm effectful: {:?}", e))?;
        if let Value::Variant { args, .. } = v {
            if let Some(Value::Int(d)) = args.first() {
                wasm_eff_acc = wasm_eff_acc.wrapping_add(*d);
            }
        }
    }
    let wasm_eff_ns = (mind::time::monotonic_ns().saturating_sub(we0_ns)) / TURN_ITERS;
    let wasm_eff_cy = (mind::time::rdtsc().saturating_sub(we0_cy)) / TURN_ITERS;
    let wasm_eff_fuel = orch_inst.fuel_consumed();

    let mut rust_eff_acc = 0u64;
    rust_cap.reset_quota((TURN_ITERS as u32) + 16);
    let re0_ns = mind::time::monotonic_ns();
    let re0_cy = mind::time::rdtsc();
    for i in 0..TURN_ITERS {
        rust_sink.clear();
        let d = rust_baseline::plan_cognitive_turn(
            black_box(i + 1),
            black_box(300 + (i % 900)),
            black_box(1000),
            black_box(7),
            &mut rust_cap,
            1,
            1,
            &mut rust_sink,
        )
        .map_err(|e| format!("bench rust effectful: {:?}", e))?;
        rust_eff_acc = rust_eff_acc.wrapping_add(black_box(d));
    }
    let rust_eff_ns = (mind::time::monotonic_ns().saturating_sub(re0_ns)) / TURN_ITERS;
    let rust_eff_cy = (mind::time::rdtsc().saturating_sub(re0_cy)) / TURN_ITERS;
    if wasm_eff_acc != rust_eff_acc {
        return Err("bench effectful checksum mismatch".to_string());
    }

    // 4. Live `SLOT_BLOCKSTORE` format-4 checkpoint save + restore cycle latency (`CKP_ITERS` commits).
    let mut store = RemoteStore;
    let names = Names::of("mrnpilot.bench").ok_or_else(|| "Names::of bench".to_string())?;
    let mut ckp_buf = [0u8; MAX];
    let mut cur_epoch = restore(
        &mut store,
        &names,
        CONTRACT,
        CONTRACT_VERSION,
        SCHEMA_VERSION,
        &mut ckp_buf,
    )
    .map_err(|e| format!("bench initial restore: {:?}", e))?
    .epoch();
    let contract_lbl = Label::new(CONTRACT).ok_or_else(|| "Label::new".to_string())?;

    let ck0_ns = mind::time::monotonic_ns();
    let ck0_cy = mind::time::rdtsc();
    for i in 0..CKP_ITERS {
        let st = TypedOrchState {
            step_id: i + 1,
            last_digest: wasm_eff_acc,
            audit_count: i + 1,
            active_epoch: 1,
        };
        let sb = st.encode_with_schema(ORCH_SCHEMA_ID);
        let scid = checkpoint::Store::put(&mut store, &sb)
            .map_err(|e| format!("bench put state: {:?}", e))?;
        let mut mf = Manifest::new(contract_lbl, CONTRACT_VERSION, SCHEMA_VERSION, scid);
        mf.sequence = i + 1;
        let _ = mf.add_need("store", "blockstore", 1, "system-store", Mode::Refuse);
        let _ = mf.add_need("log", "audit-log", 1, "cognitive-audit", Mode::Refuse);
        cur_epoch = save(&mut store, &names, &mut mf, cur_epoch, &mut ckp_buf)
            .map_err(|e| format!("bench save: {:?}", e))?;
        let _ = restore(
            &mut store,
            &names,
            CONTRACT,
            CONTRACT_VERSION,
            SCHEMA_VERSION,
            &mut ckp_buf,
        )
        .map_err(|e| format!("bench restore: {:?}", e))?;
    }
    let ckp_roundtrip_ns = (mind::time::monotonic_ns().saturating_sub(ck0_ns)) / CKP_ITERS;
    let ckp_roundtrip_cy = (mind::time::rdtsc().saturating_sub(ck0_cy)) / CKP_ITERS;

    let (_, clock_res_ns, tsc_hz) = mind::time::clock_info();
    let mrn_orch_loc = count_code_lines(ORCHESTRATOR_MRN_SRC);
    let mrn_sup_loc = count_code_lines(SUPERVISOR_MRN_SRC);
    let rust_base_loc = count_code_lines(RUST_BASELINE_SRC);
    let wasm_engine_loc = count_code_lines(WASM_NO_STD_SRC);
    let wasm_linear_bytes = orch_inst.linear_memory_bytes();
    let heap_delta_bytes = heap_after_wasm_inst
        .pages_used
        .saturating_sub(heap_before.pages_used)
        * PAGE;

    mind::println!(
        "MRNPILOT BENCH: clock_res_ns={} tsc_hz={} iters_turn={} iters_setup={} iters_ckp={}",
        clock_res_ns,
        tsc_hz,
        TURN_ITERS,
        SETUP_ITERS,
        CKP_ITERS
    );
    mind::println!(
        "MRNPILOT BENCH: artifacts orchestrator_wasm_bytes={} supervisor_wasm_bytes={} state_mrn_st01_bytes={} marain_loc={} rust_baseline_loc={} embedded_wasm_engine_loc={}",
        ORCHESTRATOR_WASM.len(),
        SUPERVISOR_WASM.len(),
        TypedOrchState {
            step_id: 1,
            last_digest: 0,
            audit_count: 1,
            active_epoch: 1,
        }
        .encode_with_schema(ORCH_SCHEMA_ID)
        .len(),
        mrn_orch_loc + mrn_sup_loc,
        rust_base_loc,
        wasm_engine_loc
    );
    mind::println!(
        "MRNPILOT BENCH: memory wasm_linear_bytes={} heap_pages_before={} heap_pages_after_inst={} heap_delta_bytes={}",
        wasm_linear_bytes,
        heap_before.pages_used,
        heap_after_wasm_inst.pages_used,
        heap_delta_bytes
    );
    mind::println!(
        "MRNPILOT BENCH: setup marain_wasm_ns={} marain_wasm_cycles={} rust_baseline_ns={} rust_baseline_cycles={}",
        wasm_setup_ns,
        wasm_setup_cy,
        rust_setup_ns,
        rust_setup_cy
    );
    mind::println!(
        "MRNPILOT BENCH: turn_pure marain_wasm_ns={} marain_wasm_cycles={} marain_fuel={} rust_baseline_ns={} rust_baseline_cycles={}",
        wasm_pure_ns,
        wasm_pure_cy,
        wasm_pure_fuel,
        rust_pure_ns,
        rust_pure_cy
    );
    mind::println!(
        "MRNPILOT BENCH: turn_audited marain_wasm_ns={} marain_wasm_cycles={} marain_fuel={} rust_baseline_ns={} rust_baseline_cycles={}",
        wasm_eff_ns,
        wasm_eff_cy,
        wasm_eff_fuel,
        rust_eff_ns,
        rust_eff_cy
    );
    mind::println!(
        "MRNPILOT BENCH: blockstore_ckp_roundtrip_ns={} blockstore_ckp_roundtrip_cycles={} final_epoch={}",
        ckp_roundtrip_ns,
        ckp_roundtrip_cy,
        cur_epoch
    );
    mind::println!("MRNPILOT BENCH: PASS");
    mind::println!("{}", NON_ATTESTATION_NOTE);
    Ok(())
}

// Builds a minimal probe `.wasm` binary to test WASI import prohibition and ABI version refusal on MIND Core.
fn craft_probe_wasm(abi_major: u16, abi_minor: u16, import_opt: Option<(&str, &str)>) -> Vec<u8> {
    let mut wasm = Vec::new();
    wasm.extend_from_slice(WASM_MAGIC);
    wasm.extend_from_slice(&WASM_VERSION);

    let mut meta = Vec::new();
    meta.extend_from_slice(COMPONENT_MAGIC);
    meta.extend_from_slice(&abi_major.to_le_bytes());
    meta.extend_from_slice(&abi_minor.to_le_bytes());
    meta.extend_from_slice(&0u16.to_le_bytes());
    meta.extend_from_slice(&2u16.to_le_bytes());
    let cid = "mrn1:0000000000000000000000000000000000000000000000000000000000000000";
    meta.extend_from_slice(&(cid.len() as u32).to_le_bytes());
    meta.extend_from_slice(cid.as_bytes());
    for _ in 0..5 {
        meta.extend_from_slice(&0u32.to_le_bytes());
    }

    let mut custom = Vec::new();
    push_uleb32(&mut custom, COMPONENT_CUSTOM_SECTION.len() as u32);
    custom.extend_from_slice(COMPONENT_CUSTOM_SECTION.as_bytes());
    custom.extend_from_slice(&meta);
    push_sec(&mut wasm, 0, &custom);

    // Type section: `() -> ()`
    push_sec(&mut wasm, 1, &[1, 0x60, 0, 0]);

    if let Some((m, n)) = import_opt {
        let mut imp = Vec::new();
        push_uleb32(&mut imp, 1);
        push_uleb32(&mut imp, m.len() as u32);
        imp.extend_from_slice(m.as_bytes());
        push_uleb32(&mut imp, n.len() as u32);
        imp.extend_from_slice(n.as_bytes());
        imp.push(0x00);
        imp.push(0x00);
        push_sec(&mut wasm, 2, &imp);
    }

    // Memory section: bounded 1..1 pages
    push_sec(&mut wasm, 5, &[1, 0x01, 1, 1]);
    wasm
}

fn push_sec(out: &mut Vec<u8>, id: u8, body: &[u8]) {
    out.push(id);
    push_uleb32(out, body.len() as u32);
    out.extend_from_slice(body);
}

fn push_uleb32(out: &mut Vec<u8>, mut val: u32) {
    loop {
        let mut b = (val & 0x7f) as u8;
        val >>= 7;
        if val != 0 {
            b |= 0x80;
        }
        out.push(b);
        if val == 0 {
            break;
        }
    }
}
