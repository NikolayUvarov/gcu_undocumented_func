//! `mind::checkpoint` format-4 session persistence, logical `Need` rebinding (MC-6.11, RFC 001 §9), epoch fencing
//! (MC-6.12), pre/post effect journaling (MC-6.10, Appendix B.4), and CAR v1 move/import across stores (313,
//! 260-AGT-0005).
use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use crate::args::{EXIT_CONFIG, EXIT_FENCED};
use crate::car::{self, Exported, Imported, Named, Outcome as CarOutcome, Source as CarSource, Store as CarStore, Target as CarTarget};
use crate::checkpoint::{
    self, rebind, release, released, restore, save, Error as CkptError, Label, Manifest, Mode,
    Names, Need, Offer, Outcome, Rebinding, Restored, FORMAT, LABEL, MAX,
};
use crate::cid::{Cid, Codec};
use crate::dag::{self, Blocks, CHUNK, FANOUT, NODE_MAX};
use crate::llm::JsonParser;
use crate::session::{LoopError, Session, SESSION_BYTES_MAX};
use crate::tools::Workspace;

pub const CONTRACT: &str = "agent";
pub const CONTRACT_VERSION: u16 = 1;
pub const SCHEMA: u16 = 1;
const CAR_WALK_STEPS: u64 = 4096;

/// Logical needs recorded in every format-4 `agent` checkpoint manifest (never capabilities, MC-6.11, RFC 001 §9).
pub const AGENT_NEEDS: [(&str, &str, u8, &str, Mode); 4] = [
    ("store", "mind:blockstore", 2, "checkpoint", Mode::Refuse),
    ("project", "mind:vfs", 2, "project", Mode::Degrade),
    ("shell", "mind:shell", 1, "commands", Mode::Degrade),
    ("llm", "mind:tls", 2, "https", Mode::Degrade),
];

/// Current capability presence for rebinding a restored `agent` checkpoint (`rebind`, MC-6.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldNeeds {
    pub store_major: Option<u8>,
    pub project_major: Option<u8>,
    pub shell_major: Option<u8>,
    pub llm_major: Option<u8>,
}

impl HeldNeeds {
    #[allow(dead_code)]
    pub const ALL: Self = Self {
        store_major: Some(2),
        project_major: Some(2),
        shell_major: Some(1),
        llm_major: Some(2),
    };

    pub fn offer(&self, need: &Need) -> Offer {
        let Some(&(binding, interface, expected_major, _, _)) =
            AGENT_NEEDS.iter().find(|n| n.0 == need.binding.as_str())
        else {
            return Offer::Missing;
        };
        if need.interface.as_str() != interface {
            return Offer::Missing;
        }
        let held_major = match binding {
            "store" => self.store_major,
            "project" => self.project_major,
            "shell" => self.shell_major,
            "llm" => self.llm_major,
            _ => None,
        };
        let Some(actual) = held_major else {
            return Offer::Missing;
        };
        let _ = expected_major;
        if need.major != actual {
            return Offer::Version(actual);
        }
        Offer::Held
    }
}

/// Formats `agent.<session_id>` and returns its `checkpoint/agent.<id>` & `checkpoint/agent.<id>/state` names.
pub fn session_names(session_id: &str) -> Result<(Label, Names), String> {
    let trimmed = session_id.trim();
    if trimmed.is_empty() {
        return Err("SESSION ID MUST NOT BE EMPTY".into());
    }
    let comp = format!("{}.{}", CONTRACT, trimmed);
    if comp.len() > LABEL {
        return Err(format!("SESSION ID {:?} EXCEEDS CHECKPOINT LABEL LIMIT", trimmed));
    }
    let label = Label::new(&comp).ok_or_else(|| format!("INVALID SESSION ID {:?}", trimmed))?;
    let names = Names::of(&comp).ok_or_else(|| format!("INVALID SESSION ID {:?}", trimmed))?;
    Ok((label, names))
}

/// Formats a 64-bit random seed into an 8-character decimal session ID (`s1000000`..=`s9999999`) that fits FAT16 8.3
/// (`sXXXXXXX.car`) and `checkpoint/agent.sXXXXXXX` labels while avoiding cross-store counter collisions (`MC-6.12`).
pub fn format_session_id_from_seed(seed: u64) -> String {
    let mut z = seed.wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^= z >> 31;
    let n = 1_000_000 + (z % 9_000_000);
    format!("s{:07}", n)
}

#[allow(dead_code)]
pub fn is_auto_session_id(id: &str) -> bool {
    id.len() == 8 && id.starts_with('s') && id.bytes().skip(1).all(|b| b.is_ascii_digit())
}

/// Shortens an effect description (`tool:target`) to a printable ASCII checkpoint `Label` (<= 32 bytes).
pub fn make_effect_label(tool_name: &str, target: &str) -> String {
    let mut out = String::new();
    let push_clean = |dst: &mut String, src: &str, limit: usize| {
        for ch in src.chars() {
            if dst.len() >= limit {
                break;
            }
            let b = ch as u32;
            if (0x21..0x7f).contains(&b) {
                dst.push(ch);
            } else if ch.is_ascii_whitespace() {
                dst.push('_');
            }
        }
    };
    push_clean(&mut out, tool_name, 18);
    if !target.is_empty() && out.len() + 2 <= LABEL {
        out.push(':');
        push_clean(&mut out, target, LABEL);
    }
    if out.is_empty() {
        out.push_str("effect");
    }
    out
}

/// Stores `bytes` as a canonical `mind::dag` object (1 `Raw` block up to 16 KiB, or height-1 `DagCbor` over `Raw` chunks)
/// without allocating a 110 KiB `dag::Builder` on MIND Core's 64 KiB stack.
pub fn put_state_dag<B: Blocks>(blocks: &mut B, bytes: &[u8]) -> Result<Cid, String> {
    if bytes.len() > CHUNK * FANOUT {
        return Err(format!("session state ({} bytes) exceeds DAG height-1 limit", bytes.len()));
    }
    if bytes.len() <= CHUNK {
        let cid = blocks.put(Codec::Raw, bytes).map_err(|e| format!("DAG raw put failed: {:?}", e))?;
        if cid != Cid::of(Codec::Raw, bytes) {
            return Err("blockstore returned mismatched CID on raw block".into());
        }
        return Ok(cid);
    }
    let mut links = Vec::with_capacity(bytes.len().div_ceil(CHUNK));
    let mut at = 0;
    while at < bytes.len() {
        let end = (at + CHUNK).min(bytes.len());
        let piece = &bytes[at..end];
        let cid = blocks.put(Codec::Raw, piece).map_err(|e| format!("DAG chunk put failed: {:?}", e))?;
        if cid != Cid::of(Codec::Raw, piece) {
            return Err("blockstore returned mismatched CID on chunk".into());
        }
        links.push(cid);
        at = end;
    }
    let mut node_buf = vec![0u8; NODE_MAX];
    let len = dag::encode(bytes.len() as u64, &links, &mut node_buf);
    let root = blocks
        .put(Codec::DagCbor, &node_buf[..len])
        .map_err(|e| format!("DAG node put failed: {:?}", e))?;
    if root != Cid::of(Codec::DagCbor, &node_buf[..len]) {
        return Err("blockstore returned mismatched CID on DAG root".into());
    }
    Ok(root)
}

/// Reads and verifies every node and chunk of a `mind::dag` session state root against its CID and canonical shape.
pub fn read_state_dag<B: Blocks>(blocks: &mut B, root: &Cid) -> Result<Vec<u8>, String> {
    let mut buf_vec = vec![0u8; CHUNK];
    let mut chunk_vec = vec![0u8; CHUNK];
    let buf: &mut [u8; CHUNK] = buf_vec.as_mut_slice().try_into().unwrap();
    let chunk: &mut [u8; CHUNK] = chunk_vec.as_mut_slice().try_into().unwrap();
    let total = dag::size(blocks, root, buf).map_err(|e| format!("checkpoint state DAG invalid: {:?}", e))?;
    if total > SESSION_BYTES_MAX as u64 {
        return Err(format!("checkpoint state ({} bytes) exceeds {} byte limit", total, SESSION_BYTES_MAX));
    }
    let mut out = Vec::with_capacity(total as usize);
    dag::each_chunk(blocks, root, buf, chunk, |_, piece| {
        out.extend_from_slice(piece);
        Ok(())
    })
    .map_err(|e| format!("checkpoint state DAG corrupt or incomplete: {:?}", e))?;
    Ok(out)
}

pub fn format_ckpt_error(session_id: &str, err: CkptError) -> (i32, String) {
    match err {
        CkptError::Version(found) => (
            EXIT_CONFIG,
            format!(
                "SESSION {} CHECKPOINT FORMAT {} REFUSED: EXPECTED FORMAT {} (MC-12.4)",
                session_id, found, FORMAT
            ),
        ),
        CkptError::Contract(found) => (
            EXIT_CONFIG,
            format!(
                "SESSION {} CHECKPOINT CONTRACT VERSION {} REFUSED: EXPECTED {} {} (MC-12.4)",
                session_id, found, CONTRACT, CONTRACT_VERSION
            ),
        ),
        CkptError::Schema(found) => (
            EXIT_CONFIG,
            format!(
                "SESSION {} STATE SCHEMA {} REFUSED: EXPECTED SCHEMA {} (MC-12.4)",
                session_id, found, SCHEMA
            ),
        ),
        CkptError::Fenced => (
            EXIT_FENCED,
            format!(
                "FENCED: SESSION {} WAS SUPERSEDED BY ANOTHER INSTANCE; NOTHING SAVED (MC-6.12)",
                session_id
            ),
        ),
        CkptError::Released(epoch) => (
            EXIT_FENCED,
            format!(
                "RELEASED: SESSION {} WAS MOVED OUT OF THIS STORE AT EPOCH {}; NOTHING RESTORED OR SAVED HERE (MC-6.12)",
                session_id, epoch
            ),
        ),
        CkptError::Inconsistent => (
            EXIT_CONFIG,
            format!("SESSION {} CHECKPOINT NAMES DISAGREE (INCONSISTENT)", session_id),
        ),
        other => (EXIT_CONFIG, format!("SESSION {} CHECKPOINT ERROR: {:?}", session_id, other)),
    }
}

pub fn new_agent_manifest(state_cid: Cid) -> Result<Box<Manifest>, String> {
    let contract = Label::new(CONTRACT).ok_or("invalid contract label")?;
    let mut m = Box::new(Manifest::new(contract, CONTRACT_VERSION, SCHEMA, state_cid));
    m.add_resource("blockstore").map_err(|e| format!("add_resource: {:?}", e))?;
    for (binding, interface, major, resource, mode) in AGENT_NEEDS {
        m.add_need(binding, interface, major, resource, mode)
            .map_err(|e| format!("add_need {}: {:?}", binding, e))?;
    }
    Ok(m)
}

/// Restored checkpoint bundle: decoded `Session`, live `Manifest`, current store `epoch`, `Rebinding` report, and any
/// reconciliation notices produced for interrupted mid-turn effects (`MC-6.10`, `Appendix B.4`).
pub struct RestoredSession {
    pub session: Session,
    pub manifest: Box<Manifest>,
    pub epoch: u64,
    #[allow(dead_code)]
    pub rebinding: Box<Rebinding>,
    pub unmet_notices: Vec<String>,
    pub reconciliation_notices: Vec<String>,
}

#[inline(never)]
fn restore_boxed<S: checkpoint::Store>(
    store: &mut S,
    names: &Names,
    session_id: &str,
) -> Result<Result<Box<Manifest>, u64>, (i32, String)> {
    let mut buf = vec![0u8; MAX];
    match restore(store, names, CONTRACT, CONTRACT_VERSION, SCHEMA, &mut buf) {
        Ok(Restored::Found(m)) => Ok(Ok(Box::new(m))),
        Ok(Restored::Fresh { epoch }) => Ok(Err(epoch)),
        Err(e) => Err(format_ckpt_error(session_id, e)),
    }
}

#[inline(never)]
fn rebind_boxed(manifest: &Manifest, held: HeldNeeds) -> Box<Rebinding> {
    Box::new(rebind(manifest, |need| held.offer(need)))
}

/// Restores `agent.<session_id>` from `store`, checks `checkpoint::rebind` against `held`, reconciles any `Outcome::Pending`
/// file/directory effects against `ws` (`Outcome::Done` / `Outcome::Failed`) while keeping genuinely indeterminate external
/// effects `Outcome::Pending` in the manifest without re-execution (`MC-6.10`, `Appendix B.4`), and immediately writes an
/// epoch **claim** commit (`sequence + 1`, `epoch + 1`) so any older concurrent instance is fenced (`MC-6.12`).
#[inline(never)]
pub fn restore_and_claim<S>(
    store: &mut S,
    session_id: &str,
    held: HeldNeeds,
    ws: Option<&dyn Workspace>,
    parser: &mut dyn JsonParser,
) -> Result<RestoredSession, (i32, String)>
where
    S: checkpoint::Store + Blocks,
{
    let (_, names) = session_names(session_id).map_err(|m| (EXIT_CONFIG, m))?;
    let mut manifest = match restore_boxed(store, &names, session_id)? {
        Err(_) => {
            return Err((EXIT_CONFIG, format!("SESSION {:?} NOT FOUND IN BLOCKSTORE", session_id)));
        }
        Ok(m) => m,
    };
    let from_epoch = manifest.epoch;

    let rebinding = rebind_boxed(&manifest, held);
    let mut unmet_notices = Vec::new();
    for b in rebinding.unmet() {
        let action = if b.need.mode == Mode::Refuse { "REFUSED" } else { "DEGRADED" };
        let detail = match b.offer {
            Offer::Version(v) => format!("THIS BUILD SPEAKS {}@{}", b.need.interface, v),
            Offer::Refused => String::from("REFUSED BY SERVICE"),
            _ => String::from("NOT HELD"),
        };
        unmet_notices.push(format!("NEED {} NOT MET: {}; {} (MC-6.11)", b.need, detail, action));
    }
    if let Some(refused_bound) = rebinding.refused() {
        return Err((
            EXIT_CONFIG,
            format!(
                "SESSION {} NOT RESUMED: NEED {} IS NOT MET (MC-6.11)",
                session_id, refused_bound.need.binding
            ),
        ));
    }

    let state_bytes = read_state_dag(store, &manifest.state).map_err(|m| (EXIT_CONFIG, m))?;
    let mut session = Session::decode_json(&state_bytes, parser).map_err(|m| (EXIT_CONFIG, m))?;

    // Reconcile pending effects: verify scoped file/directory targets (`Done` or `Failed`), while leaving truly unknown
    // external effects (`run_command`, mutating MCP, or unexpected third-party file contents) `Outcome::Pending` in `manifest`.
    let pending_ids: Vec<u64> = manifest.pending().map(|e| e.id).collect();
    let ws_for_reconcile = if held.project_major.is_some() { ws } else { None };
    let (reconciliation_notices, settled_outcomes) =
        session.reconcile_with_workspace(ws_for_reconcile, &pending_ids);
    for (eff_id, outcome) in settled_outcomes {
        manifest.settle(eff_id, outcome);
    }

    // Epoch claim commit (MC-6.12): advances `checkpoint/agent.<id>` & `/state` from `from_epoch` to `from_epoch + 1`
    // immediately on resume so any earlier instance still holding `from_epoch` is fenced at its next save!
    let encoded = session.encode_json();
    let new_state_cid = put_state_dag(store, encoded.as_bytes()).map_err(|m| (EXIT_CONFIG, m))?;
    manifest.state = new_state_cid;
    manifest.sequence = manifest.sequence.saturating_add(1);
    let mut buf = vec![0u8; MAX];
    let new_epoch = save(store, &names, &mut manifest, from_epoch, &mut buf)
        .map_err(|e| format_ckpt_error(session_id, e))?;

    Ok(RestoredSession {
        session,
        manifest,
        epoch: new_epoch,
        rebinding,
        unmet_notices,
        reconciliation_notices,
    })
}

/// Explicitly settles every remaining `Outcome::Pending` effect in `agent.<session_id>`'s format-4 manifest and
/// `Session.effect_journal` to `outcome` (`Outcome::Done` or `Outcome::Failed`, `MC-6.10`), advancing the checkpoint epoch.
#[inline(never)]
pub fn settle_pending_effects<S>(
    store: &mut S,
    session_id: &str,
    outcome: Outcome,
    parser: &mut dyn JsonParser,
) -> Result<(usize, u64), (i32, String)>
where
    S: checkpoint::Store + Blocks,
{
    if outcome == Outcome::Pending {
        return Err((EXIT_CONFIG, "--settle REQUIRES Outcome::Done OR Outcome::Failed".into()));
    }
    let (_, names) = session_names(session_id).map_err(|m| (EXIT_CONFIG, m))?;
    let mut manifest = match restore_boxed(store, &names, session_id)? {
        Err(_) => {
            return Err((EXIT_CONFIG, format!("SESSION {:?} NOT FOUND IN BLOCKSTORE", session_id)));
        }
        Ok(m) => m,
    };
    let from_epoch = manifest.epoch;
    let state_bytes = read_state_dag(store, &manifest.state).map_err(|m| (EXIT_CONFIG, m))?;
    let mut session = Session::decode_json(&state_bytes, parser).map_err(|m| (EXIT_CONFIG, m))?;

    let pending_ids: Vec<u64> = manifest.pending().map(|e| e.id).collect();
    for &id in &pending_ids {
        manifest.settle(id, outcome);
    }
    session.settle_all_pending_by_operator(&pending_ids, outcome);

    let encoded = session.encode_json();
    let new_state_cid = put_state_dag(store, encoded.as_bytes()).map_err(|m| (EXIT_CONFIG, m))?;
    manifest.state = new_state_cid;
    manifest.sequence = manifest.sequence.saturating_add(1);
    let mut buf = vec![0u8; MAX];
    let new_epoch = save(store, &names, &mut manifest, from_epoch, &mut buf)
        .map_err(|e| format_ckpt_error(session_id, e))?;
    Ok((pending_ids.len(), new_epoch))
}

/// Releases `agent.<session_id>` in `store` (`checkpoint::release`, `MC-6.12`) so no instance in this store can ever
/// restore or save it again, and writes its last checkpoint + DAG blocks as a CAR v1 archive to `target` (`313-STO-0033`).
/// If already released earlier, re-writes the identical CAR copy from the store's retained history.
#[inline(never)]
pub fn move_session_to_car<S, T>(
    store: &mut S,
    session_id: &str,
    target: T,
) -> Result<(T, u64, Exported, bool), (i32, String)>
where
    S: checkpoint::Store + Blocks,
    T: CarTarget,
{
    let (_, names) = session_names(session_id).map_err(|m| (EXIT_CONFIG, m))?;
    let (rel, already_released) = match restore_boxed(store, &names, session_id) {
        Ok(Ok(m)) => {
            let mut buf = vec![0u8; MAX];
            let (r, _rel_epoch) = release(store, &names, m.epoch, &mut buf)
                .map_err(|e| format_ckpt_error(session_id, e))?;
            (r, false)
        }
        Ok(Err(_)) => {
            return Err((
                EXIT_CONFIG,
                format!("SESSION {:?} HAS NO CHECKPOINT IN THIS STORE: NOTHING TO MOVE", session_id),
            ));
        }
        Err((_, ref msg)) if msg.starts_with("RELEASED:") => {
            let mut buf = vec![0u8; MAX];
            let r = released(store, &names, &mut buf).map_err(|e| format_ckpt_error(session_id, e))?;
            (r, true)
        }
        Err(e) => return Err(e),
    };

    let named = [
        Named { name: names.manifest(), version: rel.epoch, root: rel.manifest },
        Named { name: names.state(), version: rel.epoch, root: rel.state },
    ];
    let mut chunk_a = vec![0u8; CHUNK];
    let mut chunk_b = vec![0u8; CHUNK];
    let buf_a: &mut [u8; CHUNK] = chunk_a.as_mut_slice().try_into().unwrap();
    let buf_b: &mut [u8; CHUNK] = chunk_b.as_mut_slice().try_into().unwrap();
    let (target, exported) = car::write(store, &named, target, CAR_WALK_STEPS, buf_a, buf_b)
        .map_err(|e| (EXIT_CONFIG, format!("CAR EXPORT OF SESSION {} FAILED: {:?}", session_id, e)))?;
    Ok((target, rel.epoch, exported, already_released))
}

/// Imports a CAR v1 session archive into `store`, verifying every block and publishing `checkpoint/agent.<id>` and
/// `checkpoint/agent.<id>/state` by compare-and-swap (`313-STO-0033`).
#[inline(never)]
pub fn import_session_car<S, R>(
    store: &mut S,
    source: R,
) -> Result<(Imported, Vec<(String, CarOutcome)>), (i32, String)>
where
    S: CarStore,
    R: CarSource,
{
    let mut chunk_a = vec![0u8; CHUNK];
    let mut chunk_b = vec![0u8; CHUNK];
    let buf_a: &mut [u8; CHUNK] = chunk_a.as_mut_slice().try_into().unwrap();
    let buf_b: &mut [u8; CHUNK] = chunk_b.as_mut_slice().try_into().unwrap();
    let mut outcomes = Vec::new();
    let imported = car::import(store, source, buf_a, buf_b, |named, outcome| {
        outcomes.push((named.name.to_string(), outcome));
    })
    .map_err(|r| (EXIT_CONFIG, format!("CAR IMPORT REFUSED AT BYTE {}: {:?}", r.at, r.error)))?;
    for (name, out) in &outcomes {
        if matches!(out, CarOutcome::Conflict { .. }) {
            return Err((
                EXIT_FENCED,
                format!(
                    "CAR IMPORT CONFLICT ON {}: TARGET STORE ALREADY HOLDS ANOTHER ROOT OR RELEASE (MC-6.12)",
                    name
                ),
            ));
        }
    }
    Ok((imported, outcomes))
}

/// Live checkpoint writer implementing `session::SessionPersistence` over any `checkpoint::Store + dag::Blocks`.
pub struct CheckpointPersistence<S> {
    pub store: S,
    pub names: Names,
    pub session_id: String,
    pub manifest: Box<Manifest>,
    pub from_epoch: u64,
}

impl<S> CheckpointPersistence<S>
where
    S: checkpoint::Store + Blocks,
{
    /// Opens a brand-new session checkpoint (`Restored::Fresh` at `epoch`), refusing if a checkpoint or release
    /// tombstone already exists for `session_id` (`MC-6.12`).
    #[inline(never)]
    pub fn create_fresh(mut store: S, session_id: &str) -> Result<Self, (i32, String)> {
        let (_, names) = session_names(session_id).map_err(|m| (EXIT_CONFIG, m))?;
        let from_epoch = match restore_boxed(&mut store, &names, session_id)? {
            Err(epoch) => epoch,
            Ok(m) => {
                return Err((
                    EXIT_FENCED,
                    format!(
                        "SESSION {} ALREADY EXISTS IN BLOCKSTORE AT EPOCH {}: USE --resume {} INSTEAD OF CREATING FRESH (MC-6.12)",
                        session_id, m.epoch, session_id
                    ),
                ));
            }
        };
        let manifest = new_agent_manifest(Cid::raw(b"")).map_err(|m| (EXIT_CONFIG, m))?;
        Ok(Self {
            store,
            names,
            session_id: session_id.to_string(),
            manifest,
            from_epoch,
        })
    }

    /// Allocates a unique random 8-character `s\d{7}` session ID (`s1000000`..=`s9999999`) not already present or
    /// released in `store` or `existing_skip`, returning `(session_id, CheckpointPersistence)` without touching existing epochs.
    #[inline(never)]
    pub fn create_fresh_random<F>(
        mut store: S,
        existing_skip: &[String],
        mut next_seed: F,
    ) -> Result<(String, Self), (i32, String)>
    where
        F: FnMut() -> u64,
    {
        for _ in 0..32 {
            let candidate = format_session_id_from_seed(next_seed());
            if existing_skip.iter().any(|e| e == &candidate) {
                continue;
            }
            let (_, names) = session_names(&candidate).map_err(|m| (EXIT_CONFIG, m))?;
            match restore_boxed(&mut store, &names, &candidate) {
                Ok(Err(from_epoch)) => {
                    let manifest = new_agent_manifest(Cid::raw(b"")).map_err(|m| (EXIT_CONFIG, m))?;
                    return Ok((
                        candidate.clone(),
                        Self {
                            store,
                            names,
                            session_id: candidate,
                            manifest,
                            from_epoch,
                        },
                    ));
                }
                Ok(Ok(_)) => continue,
                Err((EXIT_FENCED, _)) => continue,
                Err(e) => return Err(e),
            }
        }
        Err((EXIT_CONFIG, "FAILED TO ALLOCATE UNIQUE SESSION ID AFTER 32 ATTEMPTS".into()))
    }

    pub fn from_restored(store: S, session_id: &str, restored: &RestoredSession) -> Result<Self, (i32, String)> {
        let (_, names) = session_names(session_id).map_err(|m| (EXIT_CONFIG, m))?;
        Ok(Self {
            store,
            names,
            session_id: session_id.to_string(),
            manifest: restored.manifest.clone(),
            from_epoch: restored.epoch,
        })
    }

    #[inline(never)]
    pub fn commit_state(&mut self, session: &Session) -> Result<u64, LoopError> {
        let json = session.encode_json();
        let state_cid = put_state_dag(&mut self.store, json.as_bytes())
            .map_err(|m| LoopError::ApiCode(EXIT_CONFIG, m))?;
        self.manifest.state = state_cid;
        self.manifest.sequence = self.manifest.sequence.saturating_add(1);
        let mut buf = vec![0u8; MAX];
        match save(&mut self.store, &self.names, &mut self.manifest, self.from_epoch, &mut buf) {
            Ok(next_epoch) => {
                self.from_epoch = next_epoch;
                Ok(next_epoch)
            }
            Err(e) => {
                let (code, msg) = format_ckpt_error(&self.session_id, e);
                Err(LoopError::ApiCode(code, msg))
            }
        }
    }
}

impl<S> crate::session::SessionPersistence for CheckpointPersistence<S>
where
    S: checkpoint::Store + Blocks,
{
    fn begin_effect(&mut self, session: &mut Session, tool_use_id: &str, what: &str) -> Result<u64, LoopError> {
        let eff_id = self
            .manifest
            .begin(what)
            .map_err(|_| LoopError::ApiCode(EXIT_CONFIG, "EFFECT JOURNAL FULL OF UNRECONCILED PENDING EFFECTS".into()))?;
        session.set_journal_effect_id(tool_use_id, eff_id);
        self.commit_state(session)?;
        Ok(eff_id)
    }

    fn settle_effect(&mut self, session: &Session, effect_id: u64, outcome: Outcome) -> Result<(), LoopError> {
        self.manifest.settle(effect_id, outcome);
        self.commit_state(session)?;
        Ok(())
    }

    fn save_turn(&mut self, session: &Session) -> Result<(), LoopError> {
        self.commit_state(session)?;
        Ok(())
    }
}
