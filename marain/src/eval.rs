// M2 CEK frame-stack reference evaluator: affine generation tags, single-shot handlers, capability table, and local IPC.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::rc::Rc;

use crate::ast::{BinOp, UnaryOp};
use crate::core_ir::*;
use crate::manifest::ManifestNeeds;

pub type ActorId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CapHandle {
    pub slot: u32,
    pub generation: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapPolicy {
    pub log_prefix: Option<String>,
    pub max_message_bytes: usize,
    pub max_calls: u64,
    pub canned_net_response: Option<Vec<u8>>,
}

impl Default for CapPolicy {
    fn default() -> Self {
        Self {
            log_prefix: None,
            max_message_bytes: 4096,
            max_calls: 1024,
            canned_net_response: None,
        }
    }
}

#[derive(Clone, Debug)]
struct CapEntry {
    occupied: bool,
    generation: u32,
    owner: ActorId,
    interface: String,
    revoked: bool,
    used_calls: u64,
    policy: CapPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CapError {
    TableFull,
    InvalidHandle,
    GenerationMismatch,
    WrongOwner,
    InterfaceMismatch { expected: String, found: String },
    Revoked,
    TooLarge { len: usize, max: usize },
    QuotaExceeded,
}

#[derive(Clone, Debug)]
pub struct CapTable {
    slots: Vec<CapEntry>,
}

impl CapTable {
    pub fn new(max_slots: usize) -> Self {
        let mut slots = Vec::with_capacity(max_slots);
        for _ in 0..max_slots {
            slots.push(CapEntry {
                occupied: false,
                generation: 1,
                owner: 0,
                interface: String::new(),
                revoked: false,
                used_calls: 0,
                policy: CapPolicy::default(),
            });
        }
        Self { slots }
    }

    pub fn grant(
        &mut self,
        owner: ActorId,
        interface: impl Into<String>,
        policy: CapPolicy,
    ) -> Result<CapHandle, CapError> {
        for (idx, entry) in self.slots.iter_mut().enumerate() {
            if !entry.occupied {
                entry.occupied = true;
                entry.owner = owner;
                entry.interface = interface.into();
                entry.revoked = false;
                entry.used_calls = 0;
                entry.policy = policy;
                return Ok(CapHandle {
                    slot: idx as u32,
                    generation: entry.generation,
                });
            }
        }
        Err(CapError::TableFull)
    }

    pub fn revoke(&mut self, handle: CapHandle) -> Result<(), CapError> {
        let entry = self
            .slots
            .get_mut(handle.slot as usize)
            .ok_or(CapError::InvalidHandle)?;
        if !entry.occupied {
            return Err(CapError::InvalidHandle);
        }
        if entry.generation != handle.generation {
            return Err(CapError::GenerationMismatch);
        }
        entry.revoked = true;
        Ok(())
    }

    pub fn release_slot(&mut self, handle: CapHandle) -> Result<(), CapError> {
        let entry = self
            .slots
            .get_mut(handle.slot as usize)
            .ok_or(CapError::InvalidHandle)?;
        if !entry.occupied {
            return Err(CapError::InvalidHandle);
        }
        if entry.generation != handle.generation {
            return Err(CapError::GenerationMismatch);
        }
        // Increment generation on slot release to exclude ABA reuse (RFC 001 §11).
        entry.occupied = false;
        entry.revoked = true;
        entry.generation = entry.generation.wrapping_add(1).max(1);
        Ok(())
    }

    pub fn transfer_owner(&mut self, handle: CapHandle, from: ActorId, to: ActorId) -> Result<(), CapError> {
        let entry = self
            .slots
            .get_mut(handle.slot as usize)
            .ok_or(CapError::InvalidHandle)?;
        if !entry.occupied {
            return Err(CapError::InvalidHandle);
        }
        if entry.generation != handle.generation {
            return Err(CapError::GenerationMismatch);
        }
        if entry.owner != from {
            return Err(CapError::WrongOwner);
        }
        if entry.revoked {
            return Err(CapError::Revoked);
        }
        entry.owner = to;
        Ok(())
    }

    pub fn check_and_use(
        &mut self,
        handle: CapHandle,
        caller: ActorId,
        expected_interface: &str,
        payload_bytes: usize,
    ) -> Result<CapPolicy, CapError> {
        let entry = self
            .slots
            .get_mut(handle.slot as usize)
            .ok_or(CapError::InvalidHandle)?;
        if !entry.occupied {
            return Err(CapError::InvalidHandle);
        }
        if entry.generation != handle.generation {
            return Err(CapError::GenerationMismatch);
        }
        if entry.owner != caller {
            return Err(CapError::WrongOwner);
        }
        if entry.interface != expected_interface {
            return Err(CapError::InterfaceMismatch {
                expected: expected_interface.to_string(),
                found: entry.interface.clone(),
            });
        }
        if entry.revoked {
            return Err(CapError::Revoked);
        }
        if payload_bytes > entry.policy.max_message_bytes {
            return Err(CapError::TooLarge {
                len: payload_bytes,
                max: entry.policy.max_message_bytes,
            });
        }
        if entry.used_calls >= entry.policy.max_calls {
            return Err(CapError::QuotaExceeded);
        }
        entry.used_calls += 1;
        Ok(entry.policy.clone())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Unit,
    Bool(bool),
    Int(u64),
    String(String),
    Bytes(Vec<u8>),
    List(Vec<Value>),
    Record {
        name: String,
        fields: BTreeMap<String, Value>,
    },
    Variant {
        enum_name: String,
        variant: String,
        args: Vec<Value>,
    },
    Iso {
        id: u32,
        generation: u32,
    },
    Val(Box<Value>),
    Linear {
        id: u32,
        generation: u32,
    },
    Ref {
        slot: Rc<RefCell<EnvSlot>>,
    },
    Cap(CapHandle),
    Endpoint {
        channel_id: u32,
        contract: String,
        state: String,
        generation: u32,
    },
    Receiver {
        channel_id: u32,
        contract: String,
        generation: u32,
    },
    FnRef {
        sym: SymbolRef,
        rec_group: Option<Vec<CoreFnDecl>>,
    },
    Closure {
        params_len: usize,
        body: CoreExpr,
        env: Env,
        rec_group: Option<Vec<CoreFnDecl>>,
    },
    Continuation(u32),
}

impl Value {
    pub fn estimated_bytes(&self, iso_heap: &[IsoCell]) -> usize {
        match self {
            Value::Unit => 0,
            Value::Bool(_) => 1,
            Value::Int(_) => 8,
            Value::String(s) => s.len(),
            Value::Bytes(b) => b.len(),
            Value::List(xs) => xs.iter().map(|v| v.estimated_bytes(iso_heap)).sum(),
            Value::Record { fields, .. } => fields.values().map(|v| v.estimated_bytes(iso_heap)).sum(),
            Value::Variant { args, .. } => 4 + args.iter().map(|v| v.estimated_bytes(iso_heap)).sum::<usize>(),
            Value::Iso { id, .. } => iso_heap
                .get(*id as usize)
                .and_then(|c| c.value.as_ref())
                .map(|v| v.estimated_bytes(iso_heap))
                .unwrap_or(0),
            Value::Val(inner) => inner.estimated_bytes(iso_heap),
            Value::Linear { .. } | Value::Cap(_) | Value::Endpoint { .. } | Value::Receiver { .. } => 8,
            Value::Ref { .. } | Value::FnRef { .. } | Value::Closure { .. } | Value::Continuation(_) => 8,
        }
    }

    pub fn contains_cap(&self, iso_heap: &[IsoCell]) -> bool {
        match self {
            Value::Cap(_) => true,
            Value::List(xs) | Value::Variant { args: xs, .. } => xs.iter().any(|v| v.contains_cap(iso_heap)),
            Value::Record { fields, .. } => fields.values().any(|v| v.contains_cap(iso_heap)),
            Value::Val(inner) => inner.contains_cap(iso_heap),
            Value::Iso { id, .. } => iso_heap
                .get(*id as usize)
                .and_then(|c| c.value.as_ref())
                .map(|v| v.contains_cap(iso_heap))
                .unwrap_or(false),
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct IsoCell {
    pub generation: u32,
    pub alive: bool,
    pub value: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvSlot {
    pub value: Value,
    pub non_copyable: bool,
    pub moved: bool,
}

type Env = Vec<Rc<RefCell<EnvSlot>>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrapKind {
    IntegerOverflow,
    DivisionByZero,
    Explicit(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvalError {
    Trap(TrapKind),
    UseAfterMove(&'static str),
    DoubleResume,
    ContinuationEscaped,
    CapabilityDenied(CapError),
    UnhandledEffect { effect: String, op: String },
    BudgetExhausted(&'static str),
    InvalidProgram(String),
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvalError::Trap(TrapKind::IntegerOverflow) => {
                write!(f, "runtime trap: deterministic integer overflow (RFC 001 §3.1)")
            }
            EvalError::Trap(TrapKind::DivisionByZero) => {
                write!(f, "runtime trap: integer division or remainder by zero (RFC 001 §3.1)")
            }
            EvalError::Trap(TrapKind::Explicit(msg)) => write!(f, "runtime trap: {}", msg),
            EvalError::UseAfterMove(ctx) => {
                write!(f, "runtime ownership refusal: use after MOVE ({}) (MC-2.5, RFC 001 §5, §15.1)", ctx)
            }
            EvalError::DoubleResume => write!(
                f,
                "runtime handler refusal: single-shot continuation resumed more than once (RFC 001 §4.2, §15 M2)"
            ),
            EvalError::ContinuationEscaped => {
                write!(f, "runtime handler refusal: continuation escaped its handler scope (RFC 001 §4.2)")
            }
            EvalError::CapabilityDenied(ce) => {
                write!(f, "runtime capability refusal: {:?} (MC-3.1, RFC 001 §11)", ce)
            }
            EvalError::UnhandledEffect { effect, op } => {
                write!(f, "runtime effect refusal: unhandled effect `{}.{}` (MC-11.2)", effect, op)
            }
            EvalError::BudgetExhausted(what) => {
                write!(f, "runtime budget refusal: {} (MC-5.1, RFC 001 §6.2)", what)
            }
            EvalError::InvalidProgram(msg) => write!(f, "runtime invalid IR: {}", msg),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvalBudget {
    pub fuel_steps: u64,
    pub max_call_depth: usize,
    pub max_heap_objects: usize,
}

impl Default for EvalBudget {
    fn default() -> Self {
        Self {
            fuel_steps: 50_000,
            max_call_depth: 128,
            max_heap_objects: 4096,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectBinding {
    // Pure in-module handler (such as `DenyNet` in RFC 001 §12), holding zero capabilities.
    PureHandler {
        handler_name: String,
    },
    // Host log-service adapter bound to an explicit CapHandle; maps CapError into `Result<Unit, LogError>`.
    HostLogAdapter {
        cap: CapHandle,
        error_enum: String,
    },
    // Host network-service adapter bound to an explicit CapHandle; maps CapError into `Result<Bytes, NetError>`.
    HostNetAdapter {
        cap: CapHandle,
        error_enum: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchError {
    EntryNotFound(String),
    CodeIdMismatch { manifest: String, actual: String },
    UndeclaredManifestEffect(String),
    MissingEffectBinding { effect: String },
    HandlerNotFound(String),
    HandlerRequiresRuntimeArgs(String),
    BudgetDenied { requested: u64, reserve: u64 },
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchError::EntryNotFound(e) => write!(f, "launch refused: entrypoint `{}` not found", e),
            LaunchError::CodeIdMismatch { manifest, actual } => write!(
                f,
                "launch refused: manifest entry_code `{}` does not match resolved CodeID `{}` (RFC 001 §8.3, §13)",
                manifest, actual
            ),
            LaunchError::UndeclaredManifestEffect(eff) => write!(
                f,
                "launch refused: entrypoint requires effect `{}` omitted from manifest `requires_effects`",
                eff
            ),
            LaunchError::MissingEffectBinding { effect } => write!(
                f,
                "launch refused before entrypoint: mandatory effect `{}` has no bound handler in LaunchPlan (MC-3.1, RFC 001 §4.3, §12)",
                effect
            ),
            LaunchError::HandlerNotFound(h) => write!(f, "launch refused: handler `{}` not found in module", h),
            LaunchError::HandlerRequiresRuntimeArgs(h) => {
                write!(f, "launch refused: pure launch binding `{}` cannot have unprovided parameters", h)
            }
            LaunchError::BudgetDenied { requested, reserve } => write!(
                f,
                "launch refused: requested budget {} exceeds supervisor allocatable reserve {} (MC-5.1, RFC 001 §12)",
                requested, reserve
            ),
        }
    }
}

#[derive(Clone, Debug)]
pub struct LaunchPlan {
    pub actor_id: ActorId,
    pub entry_fn: String,
    pub manifest: Option<ManifestNeeds>,
    pub bindings: HashMap<String, EffectBinding>,
    pub budget: EvalBudget,
}

#[derive(Clone, Debug)]
struct QueuedIpcMsg {
    seq: u64,
    tag: String,
    payload: Value,
}

#[derive(Clone, Debug)]
struct ChannelState {
    contract: CoreContractDecl,
    sender_state: String,
    sender_gen: u32,
    receiver_gen: u32,
    sender_closed: bool,
    receiver_closed: bool,
    next_seq: u64,
    queue: VecDeque<QueuedIpcMsg>,
}

#[derive(Clone, Debug)]
struct InstalledHandler {
    effect_name: String,
    base_env: Env,
    return_clause: Option<CoreExpr>,
    op_clauses: Vec<CoreHandlerOpClause>,
    rec_group: Option<Vec<CoreFnDecl>>,
}

#[derive(Clone, Debug)]
struct ContSlot {
    consumed: bool,
    in_scope: bool,
    captured_frames: Option<Vec<Frame>>,
}

#[derive(Clone, Debug)]
enum Frame {
    LetBody {
        body: CoreExpr,
        non_copyable: bool,
        env: Env,
    },
    SeqNext {
        rest: CoreExpr,
        env: Env,
    },
    UnaryDone {
        op: UnaryOp,
    },
    BinRhs {
        op: BinOp,
        rhs: CoreExpr,
        env: Env,
    },
    BinDone {
        op: BinOp,
        lhs_val: Value,
    },
    IfBranch {
        then_b: CoreExpr,
        else_b: CoreExpr,
        env: Env,
    },
    MatchArms {
        arms: Vec<CoreMatchArm>,
        env: Env,
    },
    RecordFields {
        name: String,
        done: BTreeMap<String, Value>,
        cur_field: String,
        pending: VecDeque<(String, CoreExpr)>,
        env: Env,
    },
    FieldAccess {
        field: String,
    },
    VariantArgs {
        enum_name: String,
        variant: String,
        done: Vec<Value>,
        pending: VecDeque<CoreExpr>,
        env: Env,
    },
    CallDefArgs {
        target: SymbolRef,
        done: Vec<Value>,
        pending: VecDeque<CoreExpr>,
        env: Env,
    },
    CallBuiltinArgs {
        builtin: CoreBuiltin,
        type_args: Vec<CoreType>,
        done: Vec<Value>,
        pending: VecDeque<CoreExpr>,
        env: Env,
    },
    CallValueCallee {
        args: Vec<CoreExpr>,
        env: Env,
    },
    CallValueArgs {
        callee_val: Value,
        done: Vec<Value>,
        pending: VecDeque<CoreExpr>,
        env: Env,
    },
    FnBoundary {
        prev_rec_group: Option<Vec<CoreFnDecl>>,
    },
    PerformArgs {
        effect_name: String,
        op_name: String,
        done: Vec<Value>,
        pending: VecDeque<CoreExpr>,
        env: Env,
    },
    HandleArgs {
        body: CoreExpr,
        handler_name: String,
        done: Vec<Value>,
        pending: VecDeque<CoreExpr>,
        env: Env,
    },
    HandlerDelimiter(InstalledHandler),
    HandlerClauseGuard {
        cont_id: u32,
    },
    MoveDone,
    FreezeDone,
    DropDone,
}

enum Step {
    Eval(CoreExpr, Env),
    Apply(Value),
    Return(Value),
}

pub struct BenchRuntime {
    pub cap_table: CapTable,
    pub log_sink: Vec<String>,
    pub net_requests: Vec<String>,
    pub supervisor_fuel_reserve: u64,
    iso_heap: Vec<IsoCell>,
    linear_heap: Vec<IsoCell>,
    channels: Vec<ChannelState>,
}

impl BenchRuntime {
    pub fn new(cap_slots: usize, supervisor_fuel_reserve: u64) -> Self {
        Self {
            cap_table: CapTable::new(cap_slots),
            log_sink: Vec::new(),
            net_requests: Vec::new(),
            supervisor_fuel_reserve,
            iso_heap: Vec::new(),
            linear_heap: Vec::new(),
            channels: Vec::new(),
        }
    }

    // Launch an actor entrypoint after verifying its complete binding plan, manifest CodeID, and supervisor reserve.
    pub fn launch(
        &mut self,
        module: &CoreModule,
        plan: &LaunchPlan,
    ) -> Result<Result<Value, EvalError>, LaunchError> {
        let entry = find_fn(module, &plan.entry_fn)
            .ok_or_else(|| LaunchError::EntryNotFound(plan.entry_fn.clone()))?;

        if let Some(ref mf) = plan.manifest {
            if !entry.code_id.is_empty() && mf.entry_code != entry.code_id && mf.entry_code != module.module_code_id {
                return Err(LaunchError::CodeIdMismatch {
                    manifest: mf.entry_code.clone(),
                    actual: entry.code_id.clone(),
                });
            }
            for eff in &entry.effects.effects {
                if !mf.requires_effects.contains(eff) {
                    return Err(LaunchError::UndeclaredManifestEffect(eff.clone()));
                }
            }
        }

        if plan.budget.fuel_steps > self.supervisor_fuel_reserve {
            return Err(LaunchError::BudgetDenied {
                requested: plan.budget.fuel_steps,
                reserve: self.supervisor_fuel_reserve,
            });
        }

        // Verify complete effect binding plan BEFORE executing entrypoint (RFC 001 §4.3, §12 variant 1).
        let mut pure_wrappers: Vec<InstalledHandler> = Vec::new();
        for req_eff in &entry.effects.effects {
            match plan.bindings.get(req_eff) {
                None => {
                    return Err(LaunchError::MissingEffectBinding {
                        effect: req_eff.clone(),
                    })
                }
                Some(EffectBinding::PureHandler { handler_name }) => {
                    let hdecl = find_handler(module, handler_name)
                        .ok_or_else(|| LaunchError::HandlerNotFound(handler_name.clone()))?;
                    if !hdecl.params.is_empty() {
                        return Err(LaunchError::HandlerRequiresRuntimeArgs(handler_name.clone()));
                    }
                    pure_wrappers.push(InstalledHandler {
                        effect_name: hdecl.effect_name.clone(),
                        base_env: Vec::new(),
                        return_clause: hdecl.return_clause.clone(),
                        op_clauses: hdecl.op_clauses.clone(),
                        rec_group: None,
                    });
                }
                Some(EffectBinding::HostLogAdapter { .. } | EffectBinding::HostNetAdapter { .. }) => {}
            }
        }

        // Charge child fuel from supervisor reserve; if child traps or exhausts its budget, supervisor's remaining reserve is untouched!
        self.supervisor_fuel_reserve -= plan.budget.fuel_steps;

        let res = self.eval_fn_with_args(
            module,
            plan.actor_id,
            &plan.entry_fn,
            Vec::new(),
            &plan.bindings,
            &pure_wrappers,
            plan.budget.clone(),
        );
        Ok(res)
    }

    pub fn eval_pure(
        &mut self,
        module: &CoreModule,
        entry_fn: &str,
        args: Vec<Value>,
        budget: EvalBudget,
    ) -> Result<Value, EvalError> {
        self.eval_fn_with_args(module, 1, entry_fn, args, &HashMap::new(), &[], budget)
    }

    // Direct entry for runtime defense-in-depth tests (RFC 001 §15.1: bypassing the static compiler checker).
    pub fn eval_unchecked_module(
        &mut self,
        module: &CoreModule,
        entry_fn: &str,
        budget: EvalBudget,
    ) -> Result<Value, EvalError> {
        self.eval_fn_with_args(module, 1, entry_fn, Vec::new(), &HashMap::new(), &[], budget)
    }

    pub fn read_iso_bytes(&self, val: &Value) -> Option<Vec<u8>> {
        if let Value::Iso { id, generation } = val {
            let cell = self.iso_heap.get(*id as usize)?;
            if cell.alive && cell.generation == *generation {
                if let Some(Value::Bytes(ref b)) = cell.value {
                    return Some(b.clone());
                }
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn eval_fn_with_args(
        &mut self,
        module: &CoreModule,
        actor_id: ActorId,
        entry_fn: &str,
        args: Vec<Value>,
        host_bindings: &HashMap<String, EffectBinding>,
        pure_wrappers: &[InstalledHandler],
        budget: EvalBudget,
    ) -> Result<Value, EvalError> {
        let (fdecl, rec_group) = find_fn_with_rec(module, entry_fn)
            .ok_or_else(|| EvalError::InvalidProgram(format!("function `{}` not found", entry_fn)))?;
        if args.len() != fdecl.params.len() {
            return Err(EvalError::InvalidProgram(format!(
                "function `{}` expects {} arg(s), got {}",
                entry_fn,
                fdecl.params.len(),
                args.len()
            )));
        }

        let mut env = Vec::with_capacity(args.len());
        for (val, pty) in args.into_iter().zip(fdecl.params.iter()) {
            let non_copyable = is_runtime_non_copyable(&val, pty);
            env.push(Rc::new(RefCell::new(EnvSlot {
                value: val,
                non_copyable,
                moved: false,
            })));
        }

        let mut frames: Vec<Frame> = Vec::new();
        for h in pure_wrappers {
            frames.push(Frame::HandlerDelimiter(h.clone()));
        }
        frames.push(Frame::FnBoundary { prev_rec_group: None });

        let mut current_rec: Option<Vec<CoreFnDecl>> = rec_group;
        let mut continuations: Vec<ContSlot> = Vec::new();
        let mut fuel = budget.fuel_steps;
        let mut step = Step::Eval(fdecl.body.clone(), env);

        loop {
            if fuel == 0 {
                return Err(EvalError::BudgetExhausted("CPU step fuel budget exhausted"));
            }
            fuel -= 1;

            match step {
                Step::Eval(expr, env) => {
                    step = self.step_eval(
                        module,
                        actor_id,
                        expr,
                        env,
                        &mut frames,
                        &mut current_rec,
                        &mut continuations,
                        host_bindings,
                        &budget,
                    )?;
                }
                Step::Return(ret_val) => {
                    // Unwind frames until the enclosing `FnBoundary`!
                    let mut found_fn = false;
                    while let Some(frame) = frames.pop() {
                        match frame {
                            Frame::HandlerClauseGuard { cont_id } => {
                                if let Some(c) = continuations.get_mut(cont_id as usize) {
                                    c.in_scope = false;
                                    c.captured_frames = None;
                                }
                            }
                            Frame::FnBoundary { prev_rec_group } => {
                                current_rec = prev_rec_group;
                                found_fn = true;
                                break;
                            }
                            _ => {}
                        }
                    }
                    if !found_fn {
                        return Ok(ret_val);
                    }
                    step = Step::Apply(ret_val);
                }
                Step::Apply(val) => {
                    let Some(frame) = frames.pop() else {
                        return Ok(val);
                    };
                    step = self.step_apply(
                        module,
                        actor_id,
                        val,
                        frame,
                        &mut frames,
                        &mut current_rec,
                        &mut continuations,
                        host_bindings,
                        &budget,
                    )?;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn step_eval(
        &mut self,
        module: &CoreModule,
        actor_id: ActorId,
        expr: CoreExpr,
        env: Env,
        frames: &mut Vec<Frame>,
        current_rec: &mut Option<Vec<CoreFnDecl>>,
        continuations: &mut Vec<ContSlot>,
        host_bindings: &HashMap<String, EffectBinding>,
        budget: &EvalBudget,
    ) -> Result<Step, EvalError> {
        match expr.kind {
            CoreExprKind::Lit(lit) => Ok(Step::Apply(eval_lit(lit))),
            CoreExprKind::Local(db_idx) => {
                let slot_rc = lookup_env(&env, db_idx)?;
                let slot = slot_rc.borrow();
                if slot.moved {
                    if matches!(slot.value, Value::Continuation(_)) {
                        return Err(EvalError::DoubleResume);
                    }
                    return Err(EvalError::UseAfterMove("local binding read after MOVE"));
                }
                let v = slot.value.clone();
                drop(slot);
                self.validate_live_handle(&v)?;
                Ok(Step::Apply(v))
            }
            CoreExprKind::FnValue(sym) => Ok(Step::Apply(Value::FnRef {
                sym,
                rec_group: current_rec.clone(),
            })),
            CoreExprKind::Let { ty, value, body } => {
                let non_copy = ty.as_ref().map(|t| is_type_non_copyable(t)).unwrap_or(false);
                frames.push(Frame::LetBody {
                    body: *body,
                    non_copyable: non_copy,
                    env: env.clone(),
                });
                Ok(Step::Eval(*value, env))
            }
            CoreExprKind::Seq(first, rest) => {
                frames.push(Frame::SeqNext {
                    rest: *rest,
                    env: env.clone(),
                });
                Ok(Step::Eval(*first, env))
            }
            CoreExprKind::RecordInit { name, fields, .. } => {
                let mut q: VecDeque<(String, CoreExpr)> = fields.into_iter().collect();
                if let Some((first_name, first_expr)) = q.pop_front() {
                    frames.push(Frame::RecordFields {
                        name,
                        done: BTreeMap::new(),
                        cur_field: first_name,
                        pending: q,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(first_expr, env))
                } else {
                    Ok(Step::Apply(Value::Record {
                        name,
                        fields: BTreeMap::new(),
                    }))
                }
            }
            CoreExprKind::Field { base, field } => {
                frames.push(Frame::FieldAccess { field });
                Ok(Step::Eval(*base, env))
            }
            CoreExprKind::ConstructVariant {
                enum_name,
                variant,
                args,
                ..
            } => {
                let mut q: VecDeque<CoreExpr> = args.into_iter().collect();
                if let Some(first) = q.pop_front() {
                    frames.push(Frame::VariantArgs {
                        enum_name,
                        variant,
                        done: Vec::new(),
                        pending: q,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(first, env))
                } else {
                    Ok(Step::Apply(Value::Variant {
                        enum_name,
                        variant,
                        args: Vec::new(),
                    }))
                }
            }
            CoreExprKind::CallDef { target, args, .. } => {
                let mut q: VecDeque<CoreExpr> = args.into_iter().collect();
                if let Some(first) = q.pop_front() {
                    frames.push(Frame::CallDefArgs {
                        target,
                        done: Vec::new(),
                        pending: q,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(first, env))
                } else {
                    self.enter_def_call(module, target, Vec::new(), frames, current_rec, budget)
                }
            }
            CoreExprKind::CallBuiltin {
                builtin,
                type_args,
                args,
            } => {
                let mut q: VecDeque<CoreExpr> = args.into_iter().collect();
                if let Some(first) = q.pop_front() {
                    frames.push(Frame::CallBuiltinArgs {
                        builtin,
                        type_args,
                        done: Vec::new(),
                        pending: q,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(first, env))
                } else {
                    let v = self.exec_builtin(module, actor_id, builtin, &type_args, Vec::new(), budget)?;
                    Ok(Step::Apply(v))
                }
            }
            CoreExprKind::CallValue { callee, args } => {
                frames.push(Frame::CallValueCallee {
                    args,
                    env: env.clone(),
                });
                Ok(Step::Eval(*callee, env))
            }
            CoreExprKind::Unary { op, expr: inner } => {
                frames.push(Frame::UnaryDone { op });
                Ok(Step::Eval(*inner, env))
            }
            CoreExprKind::Binary { op, lhs, rhs } => {
                frames.push(Frame::BinRhs {
                    op,
                    rhs: *rhs,
                    env: env.clone(),
                });
                Ok(Step::Eval(*lhs, env))
            }
            CoreExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                frames.push(Frame::IfBranch {
                    then_b: *then_branch,
                    else_b: *else_branch,
                    env: env.clone(),
                });
                Ok(Step::Eval(*cond, env))
            }
            CoreExprKind::Match { scrutinee, arms } => {
                frames.push(Frame::MatchArms {
                    arms,
                    env: env.clone(),
                });
                Ok(Step::Eval(*scrutinee, env))
            }
            CoreExprKind::Return(val) => {
                // Evaluate return operand first, then unwind via a dedicated helper or special marker.
                // Actually let's evaluate `val` with a dedicated `Return` step once ready!
                // Wait: what if `val` itself performs an effect? Evaluating `val` first and converting to `Step::Return` needs a frame!
                // Let's handle `Return`: if `val` is `Lit` we could return immediately, or push a tiny sentinel:
                // even simpler, `CoreExprKind::Return` evaluates `val` and unwinds! Let's evaluate `val` by adding `ReturnVal` or directly when `val` finishes!
                // Let's check: we can evaluate `val` right inside `Frame::UnaryDone`? No, let's check below — adding `ReturnDone` to `Frame` is 3 lines!
                self.push_return_eval(*val, env, frames)
            }
            CoreExprKind::Perform {
                effect_name,
                op_name,
                args,
            } => {
                let mut q: VecDeque<CoreExpr> = args.into_iter().collect();
                if let Some(first) = q.pop_front() {
                    frames.push(Frame::PerformArgs {
                        effect_name,
                        op_name,
                        done: Vec::new(),
                        pending: q,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(first, env))
                } else {
                    self.dispatch_perform(
                        actor_id,
                        &effect_name,
                        &op_name,
                        Vec::new(),
                        frames,
                        current_rec,
                        continuations,
                        host_bindings,
                    )
                }
            }
            CoreExprKind::Handle { body, handler } => match handler {
                CoreHandlerTarget::Inline {
                    effect_name,
                    return_clause,
                    op_clauses,
                } => {
                    frames.push(Frame::HandlerDelimiter(InstalledHandler {
                        effect_name,
                        base_env: env.clone(),
                        return_clause: return_clause.map(|b| *b),
                        op_clauses,
                        rec_group: current_rec.clone(),
                    }));
                    Ok(Step::Eval(*body, env))
                }
                CoreHandlerTarget::Named { name, args, .. } => {
                    let mut q: VecDeque<CoreExpr> = args.into_iter().collect();
                    if let Some(first) = q.pop_front() {
                        frames.push(Frame::HandleArgs {
                            body: *body,
                            handler_name: name,
                            done: Vec::new(),
                            pending: q,
                            env: env.clone(),
                        });
                        Ok(Step::Eval(first, env))
                    } else {
                        self.install_named_handler(module, &name, Vec::new(), *body, env, frames)
                    }
                }
            },
            CoreExprKind::Move(inner) => {
                if let CoreExprKind::Local(db_idx) = inner.kind {
                    let slot_rc = lookup_env(&env, db_idx)?;
                    let mut slot = slot_rc.borrow_mut();
                    if slot.moved {
                        if matches!(slot.value, Value::Continuation(_)) {
                            return Err(EvalError::DoubleResume);
                        }
                        return Err(EvalError::UseAfterMove("local binding moved twice"));
                    }
                    let v = slot.value.clone();
                    if slot.non_copyable || is_value_non_copyable(&v) {
                        slot.moved = true;
                    }
                    drop(slot);
                    self.validate_live_handle(&v)?;
                    return Ok(Step::Apply(v));
                }
                frames.push(Frame::MoveDone);
                Ok(Step::Eval(*inner, env))
            }
            CoreExprKind::Borrow(inner) => {
                if let CoreExprKind::Local(db_idx) = inner.kind {
                    let slot_rc = lookup_env(&env, db_idx)?;
                    {
                        let slot = slot_rc.borrow();
                        if slot.moved {
                            return Err(EvalError::UseAfterMove("borrow of moved binding"));
                        }
                        self.validate_live_handle(&slot.value)?;
                    }
                    return Ok(Step::Apply(Value::Ref { slot: slot_rc }));
                }
                Err(EvalError::InvalidProgram("borrow requires a local binding".to_string()))
            }
            CoreExprKind::Freeze(inner) => {
                if let CoreExprKind::Local(db_idx) = inner.kind {
                    let slot_rc = lookup_env(&env, db_idx)?;
                    let mut slot = slot_rc.borrow_mut();
                    if slot.moved {
                        return Err(EvalError::UseAfterMove("freeze of moved binding"));
                    }
                    slot.moved = true;
                    let v = slot.value.clone();
                    drop(slot);
                    let frozen = self.freeze_iso_value(v)?;
                    return Ok(Step::Apply(frozen));
                }
                frames.push(Frame::FreezeDone);
                Ok(Step::Eval(*inner, env))
            }
            CoreExprKind::Drop(inner) => {
                if let CoreExprKind::Local(db_idx) = inner.kind {
                    let slot_rc = lookup_env(&env, db_idx)?;
                    let mut slot = slot_rc.borrow_mut();
                    if slot.moved {
                        if matches!(slot.value, Value::Continuation(_)) {
                            return Err(EvalError::DoubleResume);
                        }
                        return Err(EvalError::UseAfterMove("drop of already moved binding"));
                    }
                    let v = slot.value.clone();
                    if slot.non_copyable || is_value_non_copyable(&v) {
                        slot.moved = true;
                    }
                    drop(slot);
                    self.drop_runtime_value(v, continuations)?;
                    return Ok(Step::Apply(Value::Unit));
                }
                frames.push(Frame::DropDone);
                Ok(Step::Eval(*inner, env))
            }
            CoreExprKind::Trap(msg) => Err(EvalError::Trap(TrapKind::Explicit(msg))),
            CoreExprKind::Lambda { params, body, .. } => Ok(Step::Apply(Value::Closure {
                params_len: params.len(),
                body: *body,
                env,
                rec_group: current_rec.clone(),
            })),
        }
    }

    fn push_return_eval(&self, val: CoreExpr, env: Env, frames: &mut Vec<Frame>) -> Result<Step, EvalError> {
        frames.push(Frame::FieldAccess {
            field: "\0return".to_string(),
        });
        Ok(Step::Eval(val, env))
    }

    #[allow(clippy::too_many_arguments)]
    fn step_apply(
        &mut self,
        module: &CoreModule,
        actor_id: ActorId,
        val: Value,
        frame: Frame,
        frames: &mut Vec<Frame>,
        current_rec: &mut Option<Vec<CoreFnDecl>>,
        continuations: &mut Vec<ContSlot>,
        host_bindings: &HashMap<String, EffectBinding>,
        budget: &EvalBudget,
    ) -> Result<Step, EvalError> {
        match frame {
            Frame::FieldAccess { field } if field == "\0return" => Ok(Step::Return(val)),
            Frame::LetBody {
                body,
                non_copyable,
                mut env,
            } => {
                let nc = non_copyable || is_value_non_copyable(&val);
                env.push(Rc::new(RefCell::new(EnvSlot {
                    value: val,
                    non_copyable: nc,
                    moved: false,
                })));
                Ok(Step::Eval(body, env))
            }
            Frame::SeqNext { rest, env } => Ok(Step::Eval(rest, env)),
            Frame::UnaryDone { op } => match (op, val) {
                (UnaryOp::Not, Value::Bool(b)) => Ok(Step::Apply(Value::Bool(!b))),
                (UnaryOp::Neg, Value::Int(v)) => {
                    let signed = v as i64;
                    let neg = signed
                        .checked_neg()
                        .ok_or(EvalError::Trap(TrapKind::IntegerOverflow))?;
                    Ok(Step::Apply(Value::Int(neg as u64)))
                }
                _ => Err(EvalError::InvalidProgram("ill-typed unary operand".to_string())),
            },
            Frame::BinRhs { op, rhs, env } => {
                // Short-circuit `&&` and `||` (RFC 001 §3.1 strict left-to-right).
                if op == BinOp::And {
                    if let Value::Bool(false) = val {
                        return Ok(Step::Apply(Value::Bool(false)));
                    }
                } else if op == BinOp::Or {
                    if let Value::Bool(true) = val {
                        return Ok(Step::Apply(Value::Bool(true)));
                    }
                }
                frames.push(Frame::BinDone { op, lhs_val: val });
                Ok(Step::Eval(rhs, env))
            }
            Frame::BinDone { op, lhs_val } => {
                let out = eval_binop(op, lhs_val, val)?;
                Ok(Step::Apply(out))
            }
            Frame::IfBranch { then_b, else_b, env } => match val {
                Value::Bool(true) => Ok(Step::Eval(then_b, env)),
                Value::Bool(false) => Ok(Step::Eval(else_b, env)),
                _ => Err(EvalError::InvalidProgram("non-Bool condition in `if`".to_string())),
            },
            Frame::MatchArms { arms, env } => {
                for arm in arms {
                    let mut bindings = Vec::new();
                    if match_pattern(&arm.pattern, &val, &mut bindings) {
                        let mut arm_env = env;
                        for bval in bindings {
                            let nc = is_value_non_copyable(&bval);
                            arm_env.push(Rc::new(RefCell::new(EnvSlot {
                                value: bval,
                                non_copyable: nc,
                                moved: false,
                            })));
                        }
                        return Ok(Step::Eval(arm.body, arm_env));
                    }
                }
                Err(EvalError::InvalidProgram(format!(
                    "non-exhaustive match at runtime on `{:?}`",
                    val
                )))
            }
            Frame::RecordFields {
                name,
                mut done,
                cur_field,
                mut pending,
                env,
            } => {
                done.insert(cur_field, val);
                if let Some((next_field, next_expr)) = pending.pop_front() {
                    frames.push(Frame::RecordFields {
                        name,
                        done,
                        cur_field: next_field,
                        pending,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(next_expr, env))
                } else {
                    Ok(Step::Apply(Value::Record { name, fields: done }))
                }
            }
            Frame::FieldAccess { field } => {
                let target = match val {
                    Value::Ref { slot } => {
                        let s = slot.borrow();
                        if s.moved {
                            return Err(EvalError::UseAfterMove("field read through borrow of moved record"));
                        }
                        s.value.clone()
                    }
                    other => other,
                };
                match target {
                    Value::Record { mut fields, .. } => {
                        let fval = fields
                            .remove(&field)
                            .ok_or_else(|| EvalError::InvalidProgram(format!("missing record field `{}`", field)))?;
                        self.validate_live_handle(&fval)?;
                        Ok(Step::Apply(fval))
                    }
                    _ => Err(EvalError::InvalidProgram("field access on non-record".to_string())),
                }
            }
            Frame::VariantArgs {
                enum_name,
                variant,
                mut done,
                mut pending,
                env,
            } => {
                done.push(val);
                if let Some(next_expr) = pending.pop_front() {
                    frames.push(Frame::VariantArgs {
                        enum_name,
                        variant,
                        done,
                        pending,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(next_expr, env))
                } else {
                    Ok(Step::Apply(Value::Variant {
                        enum_name,
                        variant,
                        args: done,
                    }))
                }
            }
            Frame::CallDefArgs {
                target,
                mut done,
                mut pending,
                env,
            } => {
                done.push(val);
                if let Some(next_expr) = pending.pop_front() {
                    frames.push(Frame::CallDefArgs {
                        target,
                        done,
                        pending,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(next_expr, env))
                } else {
                    self.enter_def_call(module, target, done, frames, current_rec, budget)
                }
            }
            Frame::CallBuiltinArgs {
                builtin,
                type_args,
                mut done,
                mut pending,
                env,
            } => {
                done.push(val);
                if let Some(next_expr) = pending.pop_front() {
                    frames.push(Frame::CallBuiltinArgs {
                        builtin,
                        type_args,
                        done,
                        pending,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(next_expr, env))
                } else {
                    let out = self.exec_builtin(module, actor_id, builtin, &type_args, done, budget)?;
                    Ok(Step::Apply(out))
                }
            }
            Frame::CallValueCallee { args, env } => {
                let mut q: VecDeque<CoreExpr> = args.into_iter().collect();
                if let Some(first) = q.pop_front() {
                    frames.push(Frame::CallValueArgs {
                        callee_val: val,
                        done: Vec::new(),
                        pending: q,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(first, env))
                } else {
                    self.enter_value_call(module, val, Vec::new(), frames, current_rec, continuations, budget)
                }
            }
            Frame::CallValueArgs {
                callee_val,
                mut done,
                mut pending,
                env,
            } => {
                done.push(val);
                if let Some(next_expr) = pending.pop_front() {
                    frames.push(Frame::CallValueArgs {
                        callee_val,
                        done,
                        pending,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(next_expr, env))
                } else {
                    self.enter_value_call(module, callee_val, done, frames, current_rec, continuations, budget)
                }
            }
            Frame::FnBoundary { prev_rec_group } => {
                *current_rec = prev_rec_group;
                Ok(Step::Apply(val))
            }
            Frame::PerformArgs {
                effect_name,
                op_name,
                mut done,
                mut pending,
                env,
            } => {
                done.push(val);
                if let Some(next_expr) = pending.pop_front() {
                    frames.push(Frame::PerformArgs {
                        effect_name,
                        op_name,
                        done,
                        pending,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(next_expr, env))
                } else {
                    self.dispatch_perform(
                        actor_id,
                        &effect_name,
                        &op_name,
                        done,
                        frames,
                        current_rec,
                        continuations,
                        host_bindings,
                    )
                }
            }
            Frame::HandleArgs {
                body,
                handler_name,
                mut done,
                mut pending,
                env,
            } => {
                done.push(val);
                if let Some(next_expr) = pending.pop_front() {
                    frames.push(Frame::HandleArgs {
                        body,
                        handler_name,
                        done,
                        pending,
                        env: env.clone(),
                    });
                    Ok(Step::Eval(next_expr, env))
                } else {
                    self.install_named_handler(module, &handler_name, done, body, env, frames)
                }
            }
            Frame::HandlerDelimiter(h) => {
                if let Some(ret_expr) = h.return_clause {
                    let mut henv = h.base_env;
                    let nc = is_value_non_copyable(&val);
                    henv.push(Rc::new(RefCell::new(EnvSlot {
                        value: val,
                        non_copyable: nc,
                        moved: false,
                    })));
                    Ok(Step::Eval(ret_expr, henv))
                } else {
                    Ok(Step::Apply(val))
                }
            }
            Frame::HandlerClauseGuard { cont_id } => {
                if let Some(c) = continuations.get_mut(cont_id as usize) {
                    c.in_scope = false;
                    c.captured_frames = None;
                }
                Ok(Step::Apply(val))
            }
            Frame::MoveDone => {
                self.validate_live_handle(&val)?;
                Ok(Step::Apply(val))
            }
            Frame::FreezeDone => {
                let frozen = self.freeze_iso_value(val)?;
                Ok(Step::Apply(frozen))
            }
            Frame::DropDone => {
                self.drop_runtime_value(val, continuations)?;
                Ok(Step::Apply(Value::Unit))
            }
        }
    }

    fn install_named_handler(
        &self,
        module: &CoreModule,
        handler_name: &str,
        arg_vals: Vec<Value>,
        body: CoreExpr,
        body_env: Env,
        frames: &mut Vec<Frame>,
    ) -> Result<Step, EvalError> {
        let hdecl = find_handler(module, handler_name)
            .ok_or_else(|| EvalError::InvalidProgram(format!("handler `{}` not found", handler_name)))?;
        if arg_vals.len() != hdecl.params.len() {
            return Err(EvalError::InvalidProgram("handler argument count mismatch".to_string()));
        }
        let mut henv = Vec::with_capacity(arg_vals.len());
        for (v, pty) in arg_vals.into_iter().zip(hdecl.params.iter()) {
            let nc = is_runtime_non_copyable(&v, pty);
            henv.push(Rc::new(RefCell::new(EnvSlot {
                value: v,
                non_copyable: nc,
                moved: false,
            })));
        }
        frames.push(Frame::HandlerDelimiter(InstalledHandler {
            effect_name: hdecl.effect_name.clone(),
            base_env: henv,
            return_clause: hdecl.return_clause.clone(),
            op_clauses: hdecl.op_clauses.clone(),
            rec_group: None,
        }));
        Ok(Step::Eval(body, body_env))
    }

    fn enter_def_call(
        &self,
        module: &CoreModule,
        target: SymbolRef,
        args: Vec<Value>,
        frames: &mut Vec<Frame>,
        current_rec: &mut Option<Vec<CoreFnDecl>>,
        budget: &EvalBudget,
    ) -> Result<Step, EvalError> {
        let call_depth = frames.iter().filter(|f| matches!(f, Frame::FnBoundary { .. })).count();
        if call_depth >= budget.max_call_depth {
            return Err(EvalError::BudgetExhausted("maximum call stack depth exceeded"));
        }

        let (fdecl, next_rec) = match target {
            SymbolRef::RecSelf(idx) => {
                let rg = current_rec
                    .clone()
                    .ok_or_else(|| EvalError::InvalidProgram("RecSelf outside rec group".to_string()))?;
                let f = rg
                    .get(idx as usize)
                    .cloned()
                    .ok_or_else(|| EvalError::InvalidProgram("RecSelf index out of bounds".to_string()))?;
                (f, Some(rg))
            }
            SymbolRef::Def { name, .. } | SymbolRef::RecGroupMember { name, .. } => {
                find_fn_with_rec(module, &name)
                    .ok_or_else(|| EvalError::InvalidProgram(format!("function `{}` not found", name)))?
            }
            SymbolRef::External { dep_code_id, symbol } => {
                return Err(EvalError::InvalidProgram(format!(
                    "unlinked external call `{}`::`{}`",
                    dep_code_id, symbol
                )))
            }
        };

        if args.len() != fdecl.params.len() {
            return Err(EvalError::InvalidProgram("call argument count mismatch".to_string()));
        }
        let mut fenv = Vec::with_capacity(args.len());
        for (v, pty) in args.into_iter().zip(fdecl.params.iter()) {
            let nc = is_runtime_non_copyable(&v, pty);
            fenv.push(Rc::new(RefCell::new(EnvSlot {
                value: v,
                non_copyable: nc,
                moved: false,
            })));
        }
        let prev = current_rec.take();
        *current_rec = next_rec;
        frames.push(Frame::FnBoundary { prev_rec_group: prev });
        Ok(Step::Eval(fdecl.body, fenv))
    }

    #[allow(clippy::too_many_arguments)]
    fn enter_value_call(
        &self,
        module: &CoreModule,
        callee: Value,
        mut args: Vec<Value>,
        frames: &mut Vec<Frame>,
        current_rec: &mut Option<Vec<CoreFnDecl>>,
        continuations: &mut Vec<ContSlot>,
        budget: &EvalBudget,
    ) -> Result<Step, EvalError> {
        match callee {
            Value::Continuation(cont_id) => {
                let slot = continuations
                    .get_mut(cont_id as usize)
                    .ok_or_else(|| EvalError::InvalidProgram("invalid continuation id".to_string()))?;
                if slot.consumed {
                    return Err(EvalError::DoubleResume);
                }
                if !slot.in_scope {
                    return Err(EvalError::ContinuationEscaped);
                }
                if args.len() != 1 {
                    return Err(EvalError::InvalidProgram("`resume` requires 1 argument".to_string()));
                }
                slot.consumed = true;
                let captured = slot
                    .captured_frames
                    .take()
                    .ok_or(EvalError::DoubleResume)?;
                // Deep handling: `captured[0]` is `Frame::HandlerDelimiter(h)`, so splicing `captured`
                // re-installs `h` across the remainder of the resumed delimited computation (RFC 001 §4.2).
                frames.extend(captured);
                let resume_val = args.pop().unwrap();
                Ok(Step::Apply(resume_val))
            }
            Value::FnRef { sym, rec_group } => {
                let saved = current_rec.clone();
                if rec_group.is_some() {
                    *current_rec = rec_group;
                }
                let res = self.enter_def_call(module, sym, args, frames, current_rec, budget);
                if res.is_err() {
                    *current_rec = saved;
                }
                res
            }
            Value::Closure {
                params_len,
                body,
                mut env,
                rec_group,
            } => {
                let call_depth = frames.iter().filter(|f| matches!(f, Frame::FnBoundary { .. })).count();
                if call_depth >= budget.max_call_depth {
                    return Err(EvalError::BudgetExhausted("maximum call stack depth exceeded"));
                }
                if args.len() != params_len {
                    return Err(EvalError::InvalidProgram("closure argument count mismatch".to_string()));
                }
                for v in args {
                    let nc = is_value_non_copyable(&v);
                    env.push(Rc::new(RefCell::new(EnvSlot {
                        value: v,
                        non_copyable: nc,
                        moved: false,
                    })));
                }
                let prev = current_rec.take();
                *current_rec = rec_group;
                frames.push(Frame::FnBoundary { prev_rec_group: prev });
                Ok(Step::Eval(body, env))
            }
            _ => Err(EvalError::InvalidProgram("attempt to call non-function value".to_string())),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_perform(
        &mut self,
        actor_id: ActorId,
        effect_name: &str,
        op_name: &str,
        arg_vals: Vec<Value>,
        frames: &mut Vec<Frame>,
        current_rec: &mut Option<Vec<CoreFnDecl>>,
        continuations: &mut Vec<ContSlot>,
        host_bindings: &HashMap<String, EffectBinding>,
    ) -> Result<Step, EvalError> {
        // Search active stack from innermost to outermost for a matching `HandlerDelimiter`!
        let mut found_idx = None;
        for (idx, frame) in frames.iter().enumerate().rev() {
            if let Frame::HandlerDelimiter(h) = frame {
                if h.effect_name == effect_name {
                    found_idx = Some(idx);
                    break;
                }
            }
        }

        if let Some(idx) = found_idx {
            let captured = frames.split_off(idx);
            let handler = match &captured[0] {
                Frame::HandlerDelimiter(h) => h.clone(),
                _ => unreachable!(),
            };
            let clause = handler
                .op_clauses
                .iter()
                .find(|c| c.op_name == op_name)
                .cloned()
                .ok_or_else(|| {
                    EvalError::InvalidProgram(format!("handler missing clause `{}.{}`", effect_name, op_name))
                })?;
            if arg_vals.len() != clause.param_count as usize {
                return Err(EvalError::InvalidProgram("effect operation arity mismatch".to_string()));
            }

            let cont_id = continuations.len() as u32;
            continuations.push(ContSlot {
                consumed: false,
                in_scope: true,
                captured_frames: Some(captured),
            });
            frames.push(Frame::HandlerClauseGuard { cont_id });

            if handler.rec_group.is_some() {
                *current_rec = handler.rec_group;
            }
            let mut cenv = handler.base_env;
            for v in arg_vals {
                let nc = is_value_non_copyable(&v);
                cenv.push(Rc::new(RefCell::new(EnvSlot {
                    value: v,
                    non_copyable: nc,
                    moved: false,
                })));
            }
            cenv.push(Rc::new(RefCell::new(EnvSlot {
                value: Value::Continuation(cont_id),
                non_copyable: true,
                moved: false,
            })));
            return Ok(Step::Eval(clause.body, cenv));
        }

        // Otherwise check supervisor host-adapter bindings for this effect!
        match host_bindings.get(effect_name) {
            Some(EffectBinding::HostLogAdapter { cap, error_enum }) if op_name == "write" => {
                let msg = match arg_vals.first() {
                    Some(Value::String(s)) => s.clone(),
                    _ => return Err(EvalError::InvalidProgram("Log.write expects String".to_string())),
                };
                match self.cap_table.check_and_use(*cap, actor_id, "Log", msg.len()) {
                    Ok(policy) => {
                        let line = match policy.log_prefix {
                            Some(pref) => format!("{}{}", pref, msg),
                            None => msg,
                        };
                        self.log_sink.push(line);
                        Ok(Step::Apply(make_result_ok(Value::Unit)))
                    }
                    Err(ce) => {
                        let vname = match ce {
                            CapError::Revoked => "Revoked",
                            CapError::TooLarge { .. } => "TooLarge",
                            CapError::QuotaExceeded => "QuotaExceeded",
                            CapError::InvalidHandle
                            | CapError::GenerationMismatch
                            | CapError::WrongOwner
                            | CapError::InterfaceMismatch { .. }
                            | CapError::TableFull => "Denied",
                        };
                        Ok(Step::Apply(make_result_err(Value::Variant {
                            enum_name: error_enum.clone(),
                            variant: vname.to_string(),
                            args: Vec::new(),
                        })))
                    }
                }
            }
            Some(EffectBinding::HostNetAdapter { cap, error_enum }) if op_name == "fetch" => {
                let url = match arg_vals.first() {
                    Some(Value::String(s)) => s.clone(),
                    _ => return Err(EvalError::InvalidProgram("Net.fetch expects String".to_string())),
                };
                match self.cap_table.check_and_use(*cap, actor_id, "Net", url.len()) {
                    Ok(policy) => {
                        self.net_requests.push(url);
                        let bytes = policy.canned_net_response.unwrap_or_default();
                        Ok(Step::Apply(make_result_ok(Value::Bytes(bytes))))
                    }
                    Err(ce) => {
                        // A handler attached without a valid network capability is rejected cleanly (RFC 001 §12 variant 3).
                        let vname = match ce {
                            CapError::TooLarge { .. } => "TooLarge",
                            _ => "Denied",
                        };
                        let _ = error_enum;
                        if matches!(
                            ce,
                            CapError::InvalidHandle
                                | CapError::GenerationMismatch
                                | CapError::WrongOwner
                                | CapError::InterfaceMismatch { .. }
                        ) {
                            return Err(EvalError::CapabilityDenied(ce));
                        }
                        Ok(Step::Apply(make_result_err(Value::Variant {
                            enum_name: error_enum.clone(),
                            variant: vname.to_string(),
                            args: Vec::new(),
                        })))
                    }
                }
            }
            _ => Err(EvalError::UnhandledEffect {
                effect: effect_name.to_string(),
                op: op_name.to_string(),
            }),
        }
    }

    fn exec_builtin(
        &mut self,
        module: &CoreModule,
        actor_id: ActorId,
        builtin: CoreBuiltin,
        type_args: &[CoreType],
        mut args: Vec<Value>,
        budget: &EvalBudget,
    ) -> Result<Value, EvalError> {
        match builtin {
            CoreBuiltin::IsoNew => {
                if self.iso_heap.len() >= budget.max_heap_objects {
                    return Err(EvalError::BudgetExhausted("iso heap object quota exhausted"));
                }
                let inner = args.pop().unwrap();
                let id = self.iso_heap.len() as u32;
                self.iso_heap.push(IsoCell {
                    generation: 1,
                    alive: true,
                    value: Some(inner),
                });
                Ok(Value::Iso { id, generation: 1 })
            }
            CoreBuiltin::IsoInto => {
                let iso_val = args.pop().unwrap();
                self.consume_iso_value(iso_val)
            }
            CoreBuiltin::IsoRead => {
                let borrow_val = args.pop().unwrap();
                let target = deref_borrow(borrow_val)?;
                match target {
                    Value::Iso { id, generation } => {
                        let cell = self
                            .iso_heap
                            .get(id as usize)
                            .ok_or(EvalError::UseAfterMove("invalid iso id"))?;
                        if !cell.alive || cell.generation != generation {
                            return Err(EvalError::UseAfterMove("iso_read on moved iso resource"));
                        }
                        Ok(cell.value.clone().unwrap_or(Value::Unit))
                    }
                    _ => Err(EvalError::InvalidProgram("iso_read expects borrowed iso".to_string())),
                }
            }
            CoreBuiltin::ReadRef => {
                let borrow_val = args.pop().unwrap();
                deref_borrow(borrow_val)
            }
            CoreBuiltin::ValNew => {
                let inner = args.pop().unwrap();
                if inner.contains_cap(&self.iso_heap) {
                    return Err(EvalError::InvalidProgram("val_new cannot wrap capability".to_string()));
                }
                Ok(Value::Val(Box::new(inner)))
            }
            CoreBuiltin::ValGet => match args.pop().unwrap() {
                Value::Val(inner) => Ok(*inner),
                _ => Err(EvalError::InvalidProgram("val_get expects val<T>".to_string())),
            },
            CoreBuiltin::LinearNew => {
                let inner = args.pop().unwrap();
                let id = self.linear_heap.len() as u32;
                self.linear_heap.push(IsoCell {
                    generation: 1,
                    alive: true,
                    value: Some(inner),
                });
                Ok(Value::Linear { id, generation: 1 })
            }
            CoreBuiltin::LinearInto => match args.pop().unwrap() {
                Value::Linear { id, generation } => {
                    let cell = self
                        .linear_heap
                        .get_mut(id as usize)
                        .ok_or(EvalError::UseAfterMove("invalid linear id"))?;
                    if !cell.alive || cell.generation != generation {
                        return Err(EvalError::UseAfterMove("linear resource consumed twice"));
                    }
                    cell.alive = false;
                    cell.generation = cell.generation.wrapping_add(1).max(1);
                    Ok(cell.value.take().unwrap_or(Value::Unit))
                }
                _ => Err(EvalError::InvalidProgram("linear_into expects linear<T>".to_string())),
            },
            CoreBuiltin::CheckedAddU64 => {
                let b = expect_u64(&args[1])?;
                let a = expect_u64(&args[0])?;
                Ok(match a.checked_add(b) {
                    Some(v) => make_option_some(Value::Int(v)),
                    None => make_option_none(),
                })
            }
            CoreBuiltin::CheckedSubU64 => {
                let b = expect_u64(&args[1])?;
                let a = expect_u64(&args[0])?;
                Ok(match a.checked_sub(b) {
                    Some(v) => make_option_some(Value::Int(v)),
                    None => make_option_none(),
                })
            }
            CoreBuiltin::CheckedMulU64 => {
                let b = expect_u64(&args[1])?;
                let a = expect_u64(&args[0])?;
                Ok(match a.checked_mul(b) {
                    Some(v) => make_option_some(Value::Int(v)),
                    None => make_option_none(),
                })
            }
            CoreBuiltin::WrappingAddU64 => {
                let b = expect_u64(&args[1])?;
                let a = expect_u64(&args[0])?;
                Ok(Value::Int(a.wrapping_add(b)))
            }
            CoreBuiltin::WrappingSubU64 => {
                let b = expect_u64(&args[1])?;
                let a = expect_u64(&args[0])?;
                Ok(Value::Int(a.wrapping_sub(b)))
            }
            CoreBuiltin::WrappingMulU64 => {
                let b = expect_u64(&args[1])?;
                let a = expect_u64(&args[0])?;
                Ok(Value::Int(a.wrapping_mul(b)))
            }
            CoreBuiltin::ListEmpty => Ok(Value::List(Vec::new())),
            CoreBuiltin::ListPush => {
                let max_len = expect_u64(&args[2])? as usize;
                let item = args.remove(1);
                let mut xs = match args.remove(0) {
                    Value::List(v) => v,
                    _ => return Err(EvalError::InvalidProgram("list_push expects List".to_string())),
                };
                if xs.len() >= max_len {
                    Ok(make_result_err(Value::String("ListQuotaExceeded".to_string())))
                } else {
                    xs.push(item);
                    Ok(make_result_ok(Value::List(xs)))
                }
            }
            CoreBuiltin::ListLen => {
                let target = match args.pop().unwrap() {
                    Value::Ref { slot } => slot.borrow().value.clone(),
                    other => other,
                };
                match target {
                    Value::List(xs) => Ok(Value::Int(xs.len() as u64)),
                    _ => Err(EvalError::InvalidProgram("list_len expects List".to_string())),
                }
            }
            CoreBuiltin::ListGet => {
                let idx = expect_u64(&args[1])? as usize;
                let target = match args.remove(0) {
                    Value::Ref { slot } => slot.borrow().value.clone(),
                    other => other,
                };
                match target {
                    Value::List(xs) => Ok(match xs.get(idx) {
                        Some(v) => make_option_some(v.clone()),
                        None => make_option_none(),
                    }),
                    _ => Err(EvalError::InvalidProgram("list_get expects List".to_string())),
                }
            }
            CoreBuiltin::BytesLen => {
                let target = match args.pop().unwrap() {
                    Value::Ref { slot } => slot.borrow().value.clone(),
                    other => other,
                };
                match target {
                    Value::Bytes(b) => Ok(Value::Int(b.len() as u64)),
                    _ => Err(EvalError::InvalidProgram("bytes_len expects Bytes".to_string())),
                }
            }
            CoreBuiltin::StringLen => match args.pop().unwrap() {
                Value::String(s) => Ok(Value::Int(s.len() as u64)),
                _ => Err(EvalError::InvalidProgram("string_len expects String".to_string())),
            },
            CoreBuiltin::StringConcat => {
                let b = match args.pop().unwrap() {
                    Value::String(s) => s,
                    _ => return Err(EvalError::InvalidProgram("string_concat expects String".to_string())),
                };
                let a = match args.pop().unwrap() {
                    Value::String(s) => s,
                    _ => return Err(EvalError::InvalidProgram("string_concat expects String".to_string())),
                };
                Ok(Value::String(format!("{}{}", a, b)))
            }
            CoreBuiltin::CapInvoke => {
                let payload = match args.pop().unwrap() {
                    Value::String(s) => s,
                    _ => return Err(EvalError::InvalidProgram("cap_invoke payload must be String".to_string())),
                };
                let iface = match args.pop().unwrap() {
                    Value::String(s) => s,
                    _ => return Err(EvalError::InvalidProgram("cap_invoke interface must be String".to_string())),
                };
                let cap_val = deref_borrow(args.pop().unwrap())?;
                let handle = match cap_val {
                    Value::Cap(h) => h,
                    _ => return Err(EvalError::InvalidProgram("cap_invoke expects Cap".to_string())),
                };
                match self.cap_table.check_and_use(handle, actor_id, &iface, payload.len()) {
                    Ok(policy) => {
                        if iface == "Log" {
                            let line = match policy.log_prefix {
                                Some(pref) => format!("{}{}", pref, payload),
                                None => payload,
                            };
                            self.log_sink.push(line);
                            Ok(make_result_ok(Value::Bytes(Vec::new())))
                        } else if iface == "Net" {
                            self.net_requests.push(payload);
                            Ok(make_result_ok(Value::Bytes(
                                policy.canned_net_response.unwrap_or_default(),
                            )))
                        } else {
                            Ok(make_result_ok(Value::Bytes(Vec::new())))
                        }
                    }
                    Err(ce) => {
                        let code = match ce {
                            CapError::Revoked => "Revoked",
                            CapError::TooLarge { .. } => "TooLarge",
                            CapError::QuotaExceeded => "QuotaExceeded",
                            CapError::InvalidHandle | CapError::GenerationMismatch | CapError::WrongOwner => {
                                return Err(EvalError::CapabilityDenied(ce))
                            }
                            _ => "Denied",
                        };
                        Ok(make_result_err(Value::String(code.to_string())))
                    }
                }
            }
            CoreBuiltin::ChannelOpen => {
                let cname = match type_args.first() {
                    Some(CoreType::Receiver { contract })
                    | Some(CoreType::Endpoint { contract, .. })
                    | Some(CoreType::Named { name: contract, .. }) => contract.clone(),
                    _ => return Err(EvalError::InvalidProgram("channel_open missing contract".to_string())),
                };
                let cdecl = find_contract(module, &cname)
                    .ok_or_else(|| EvalError::InvalidProgram(format!("contract `{}` not found", cname)))?
                    .clone();
                let cid = self.channels.len() as u32;
                let init = cdecl.initial_state.clone();
                self.channels.push(ChannelState {
                    contract: cdecl,
                    sender_state: init.clone(),
                    sender_gen: 1,
                    receiver_gen: 1,
                    sender_closed: false,
                    receiver_closed: false,
                    next_seq: 0,
                    queue: VecDeque::new(),
                });
                let tx = Value::Endpoint {
                    channel_id: cid,
                    contract: cname.clone(),
                    state: init,
                    generation: 1,
                };
                let rx = Value::Receiver {
                    channel_id: cid,
                    contract: cname,
                    generation: 1,
                };
                Ok(Value::Variant {
                    enum_name: "ChannelPair".to_string(),
                    variant: "ChannelPair".to_string(),
                    args: vec![tx, rx],
                })
            }
            CoreBuiltin::TrySend => {
                let payload = args.pop().unwrap();
                let tag = match args.pop().unwrap() {
                    Value::String(s) => s,
                    _ => return Err(EvalError::InvalidProgram("try_send tag must be String".to_string())),
                };
                let ep = args.pop().unwrap();
                self.exec_try_send(ep, tag, payload)
            }
            CoreBuiltin::ChannelClose => {
                let ep = args.pop().unwrap();
                self.exec_channel_close(ep)
            }
            CoreBuiltin::TryRecv => {
                let rx = args.pop().unwrap();
                self.exec_try_recv(rx)
            }
            CoreBuiltin::ReceiverClose => {
                let rx = args.pop().unwrap();
                match rx {
                    Value::Receiver {
                        channel_id,
                        generation,
                        ..
                    } => {
                        let ch = self
                            .channels
                            .get_mut(channel_id as usize)
                            .ok_or(EvalError::UseAfterMove("invalid channel id"))?;
                        if ch.receiver_closed || ch.receiver_gen != generation {
                            return Err(EvalError::UseAfterMove("receiver used after close or move"));
                        }
                        ch.receiver_closed = true;
                        ch.receiver_gen = ch.receiver_gen.wrapping_add(1).max(1);
                        Ok(Value::Unit)
                    }
                    _ => Err(EvalError::InvalidProgram("receiver_close expects Receiver".to_string())),
                }
            }
        }
    }

    fn exec_try_send(&mut self, ep: Value, tag: String, payload: Value) -> Result<Value, EvalError> {
        let (channel_id, contract_name, state, generation) = match ep {
            Value::Endpoint {
                channel_id,
                contract,
                state,
                generation,
            } => (channel_id, contract, state, generation),
            _ => return Err(EvalError::InvalidProgram("try_send expects Endpoint".to_string())),
        };
        self.validate_live_handle(&payload)?;

        let (receiver_closed, capacity, max_bytes, allow_caps, next_state) = {
            let ch = self
                .channels
                .get(channel_id as usize)
                .ok_or(EvalError::UseAfterMove("invalid channel id"))?;
            if ch.sender_closed || ch.sender_gen != generation || ch.sender_state != state {
                return Err(EvalError::UseAfterMove("stale or reused Endpoint handle"));
            }
            let st_decl = ch
                .contract
                .states
                .iter()
                .find(|s| s.name == state)
                .ok_or_else(|| EvalError::InvalidProgram("invalid endpoint state".to_string()))?;
            let tr = st_decl
                .transitions
                .iter()
                .find(|t| t.tag == tag)
                .ok_or_else(|| EvalError::InvalidProgram(format!("illegal protocol transition `{}`", tag)))?;
            (
                ch.receiver_closed,
                ch.contract.capacity as usize,
                ch.contract.max_bytes as usize,
                ch.contract.allow_caps,
                tr.next_state.clone(),
            )
        };

        let same_ep = || Value::Endpoint {
            channel_id,
            contract: contract_name.clone(),
            state: state.clone(),
            generation,
        };

        // Pre-commit checks: on rejection, ownership of `payload` (and nested `iso`/`Cap`) stays intact with sender (RFC 001 §7.3)!
        if receiver_closed {
            return Ok(Value::Variant {
                enum_name: "SendOutcome".to_string(),
                variant: "Rejected".to_string(),
                args: vec![same_ep(), payload, Value::String("PeerClosed".to_string())],
            });
        }
        if !allow_caps && payload.contains_cap(&self.iso_heap) {
            return Ok(Value::Variant {
                enum_name: "SendOutcome".to_string(),
                variant: "Rejected".to_string(),
                args: vec![same_ep(), payload, Value::String("CapForbidden".to_string())],
            });
        }
        let msg_bytes = payload.estimated_bytes(&self.iso_heap);
        if msg_bytes > max_bytes {
            return Ok(Value::Variant {
                enum_name: "SendOutcome".to_string(),
                variant: "Rejected".to_string(),
                args: vec![same_ep(), payload, Value::String("TooLarge".to_string())],
            });
        }
        if self.channels[channel_id as usize].queue.len() >= capacity {
            return Ok(Value::Variant {
                enum_name: "SendOutcome".to_string(),
                variant: "Rejected".to_string(),
                args: vec![same_ep(), payload, Value::String("QueueFull".to_string())],
            });
        }

        // Atomic commit: rotate generation of every `iso<T>` inside `payload` so any bypassed sender alias traps with `UseAfterMove`!
        let transferred_payload = self.rotate_iso_generations_on_move(payload)?;
        let ch = &mut self.channels[channel_id as usize];
        let seq = ch.next_seq;
        ch.next_seq += 1;
        ch.sender_gen = ch.sender_gen.wrapping_add(1).max(1);
        ch.sender_state = next_state.clone();
        let next_gen = ch.sender_gen;
        ch.queue.push_back(QueuedIpcMsg {
            seq,
            tag,
            payload: transferred_payload,
        });

        let next_ep = Value::Endpoint {
            channel_id,
            contract: contract_name,
            state: next_state,
            generation: next_gen,
        };
        Ok(Value::Variant {
            enum_name: "SendOutcome".to_string(),
            variant: "Accepted".to_string(),
            args: vec![next_ep, Value::Int(seq)],
        })
    }

    fn exec_channel_close(&mut self, ep: Value) -> Result<Value, EvalError> {
        let (channel_id, contract_name, state, generation) = match ep {
            Value::Endpoint {
                channel_id,
                contract,
                state,
                generation,
            } => (channel_id, contract, state, generation),
            _ => return Err(EvalError::InvalidProgram("channel_close expects Endpoint".to_string())),
        };
        let ch = self
            .channels
            .get_mut(channel_id as usize)
            .ok_or(EvalError::UseAfterMove("invalid channel id"))?;
        if ch.sender_closed || ch.sender_gen != generation || ch.sender_state != state {
            return Err(EvalError::UseAfterMove("stale or already closed Endpoint"));
        }
        let target = ch
            .contract
            .states
            .iter()
            .find(|s| s.name == state)
            .and_then(|s| s.close_target.clone())
            .ok_or_else(|| EvalError::InvalidProgram("close not allowed in current state".to_string()))?;
        ch.sender_closed = true;
        ch.sender_state = target.clone();
        ch.sender_gen = ch.sender_gen.wrapping_add(1).max(1);
        Ok(Value::Endpoint {
            channel_id,
            contract: contract_name,
            state: target,
            generation: ch.sender_gen,
        })
    }

    fn exec_try_recv(&mut self, rx: Value) -> Result<Value, EvalError> {
        let (channel_id, contract_name, generation) = match rx {
            Value::Receiver {
                channel_id,
                contract,
                generation,
            } => (channel_id, contract, generation),
            _ => return Err(EvalError::InvalidProgram("try_recv expects Receiver".to_string())),
        };
        let ch = self
            .channels
            .get_mut(channel_id as usize)
            .ok_or(EvalError::UseAfterMove("invalid channel id"))?;
        if ch.receiver_closed || ch.receiver_gen != generation {
            return Err(EvalError::UseAfterMove("stale Receiver handle"));
        }
        ch.receiver_gen = ch.receiver_gen.wrapping_add(1).max(1);
        let next_rx = Value::Receiver {
            channel_id,
            contract: contract_name,
            generation: ch.receiver_gen,
        };
        if let Some(msg) = ch.queue.pop_front() {
            Ok(Value::Variant {
                enum_name: "RecvOutcome".to_string(),
                variant: "Message".to_string(),
                args: vec![next_rx, Value::String(msg.tag), msg.payload, Value::Int(msg.seq)],
            })
        } else if ch.sender_closed {
            ch.receiver_closed = true;
            Ok(Value::Variant {
                enum_name: "RecvOutcome".to_string(),
                variant: "Closed".to_string(),
                args: Vec::new(),
            })
        } else {
            Ok(Value::Variant {
                enum_name: "RecvOutcome".to_string(),
                variant: "Empty".to_string(),
                args: vec![next_rx],
            })
        }
    }

    fn rotate_iso_generations_on_move(&mut self, val: Value) -> Result<Value, EvalError> {
        match val {
            Value::Iso { id, generation } => {
                let cell = self
                    .iso_heap
                    .get_mut(id as usize)
                    .ok_or(EvalError::UseAfterMove("invalid iso id"))?;
                if !cell.alive || cell.generation != generation {
                    return Err(EvalError::UseAfterMove("iso moved twice across IPC"));
                }
                cell.generation = cell.generation.wrapping_add(1).max(1);
                let new_gen = cell.generation;
                Ok(Value::Iso {
                    id,
                    generation: new_gen,
                })
            }
            Value::Record { name, fields } => {
                let mut out = BTreeMap::new();
                for (k, v) in fields {
                    out.insert(k, self.rotate_iso_generations_on_move(v)?);
                }
                Ok(Value::Record { name, fields: out })
            }
            Value::Variant {
                enum_name,
                variant,
                args,
            } => {
                let mut out = Vec::with_capacity(args.len());
                for a in args {
                    out.push(self.rotate_iso_generations_on_move(a)?);
                }
                Ok(Value::Variant {
                    enum_name,
                    variant,
                    args: out,
                })
            }
            Value::List(xs) => {
                let mut out = Vec::with_capacity(xs.len());
                for x in xs {
                    out.push(self.rotate_iso_generations_on_move(x)?);
                }
                Ok(Value::List(out))
            }
            other => Ok(other),
        }
    }

    fn validate_live_handle(&self, val: &Value) -> Result<(), EvalError> {
        match val {
            Value::Iso { id, generation } => {
                let cell = self
                    .iso_heap
                    .get(*id as usize)
                    .ok_or(EvalError::UseAfterMove("invalid iso handle"))?;
                if !cell.alive || cell.generation != *generation {
                    return Err(EvalError::UseAfterMove("stale iso generation accessed after MOVE"));
                }
                Ok(())
            }
            Value::Linear { id, generation } => {
                let cell = self
                    .linear_heap
                    .get(*id as usize)
                    .ok_or(EvalError::UseAfterMove("invalid linear handle"))?;
                if !cell.alive || cell.generation != *generation {
                    return Err(EvalError::UseAfterMove("stale linear resource accessed after MOVE"));
                }
                Ok(())
            }
            Value::Endpoint {
                channel_id,
                state,
                generation,
                ..
            } => {
                let ch = self
                    .channels
                    .get(*channel_id as usize)
                    .ok_or(EvalError::UseAfterMove("invalid channel endpoint"))?;
                if ch.sender_gen != *generation || &ch.sender_state != state {
                    return Err(EvalError::UseAfterMove("stale protocol Endpoint state alias"));
                }
                Ok(())
            }
            Value::Receiver {
                channel_id,
                generation,
                ..
            } => {
                let ch = self
                    .channels
                    .get(*channel_id as usize)
                    .ok_or(EvalError::UseAfterMove("invalid channel receiver"))?;
                if ch.receiver_closed || ch.receiver_gen != *generation {
                    return Err(EvalError::UseAfterMove("stale Receiver alias"));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn consume_iso_value(&mut self, val: Value) -> Result<Value, EvalError> {
        match val {
            Value::Iso { id, generation } => {
                let cell = self
                    .iso_heap
                    .get_mut(id as usize)
                    .ok_or(EvalError::UseAfterMove("invalid iso id"))?;
                if !cell.alive || cell.generation != generation {
                    return Err(EvalError::UseAfterMove("iso value consumed after MOVE"));
                }
                cell.alive = false;
                cell.generation = cell.generation.wrapping_add(1).max(1);
                Ok(cell.value.take().unwrap_or(Value::Unit))
            }
            _ => Err(EvalError::InvalidProgram("expected iso<T> value".to_string())),
        }
    }

    fn freeze_iso_value(&mut self, val: Value) -> Result<Value, EvalError> {
        let inner = self.consume_iso_value(val)?;
        if inner.contains_cap(&self.iso_heap) {
            return Err(EvalError::InvalidProgram(
                "freeze refused: inner value contains authority (RFC 001 §5)".to_string(),
            ));
        }
        Ok(Value::Val(Box::new(inner)))
    }

    fn drop_runtime_value(&mut self, val: Value, continuations: &mut [ContSlot]) -> Result<(), EvalError> {
        match val {
            Value::Iso { .. } => {
                let _ = self.consume_iso_value(val)?;
                Ok(())
            }
            Value::Continuation(cid) => {
                let slot = continuations
                    .get_mut(cid as usize)
                    .ok_or_else(|| EvalError::InvalidProgram("invalid continuation id".to_string()))?;
                if slot.consumed {
                    return Err(EvalError::DoubleResume);
                }
                slot.consumed = true;
                slot.captured_frames = None;
                Ok(())
            }
            Value::Endpoint {
                channel_id,
                state,
                generation,
                ..
            } => {
                let ch = self
                    .channels
                    .get(channel_id as usize)
                    .ok_or(EvalError::UseAfterMove("invalid endpoint"))?;
                if ch.sender_gen != generation || ch.sender_state != state {
                    return Err(EvalError::UseAfterMove("drop of stale endpoint"));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

fn find_fn<'a>(module: &'a CoreModule, name: &str) -> Option<&'a CoreFnDecl> {
    for decl in &module.decls {
        match decl {
            CoreDecl::Fn(f) if f.name == name => return Some(f),
            CoreDecl::RecGroup(rg) => {
                for f in &rg.funcs {
                    if f.name == name {
                        return Some(f);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn find_fn_with_rec(module: &CoreModule, name: &str) -> Option<(CoreFnDecl, Option<Vec<CoreFnDecl>>)> {
    for decl in &module.decls {
        match decl {
            CoreDecl::Fn(f) if f.name == name => return Some((f.clone(), None)),
            CoreDecl::RecGroup(rg) => {
                for f in &rg.funcs {
                    if f.name == name {
                        return Some((f.clone(), Some(rg.funcs.clone())));
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn find_handler<'a>(module: &'a CoreModule, name: &str) -> Option<&'a CoreHandlerDecl> {
    for decl in &module.decls {
        if let CoreDecl::Handler(h) = decl {
            if h.name == name {
                return Some(h);
            }
        }
    }
    None
}

fn find_contract<'a>(module: &'a CoreModule, name: &str) -> Option<&'a CoreContractDecl> {
    for decl in &module.decls {
        if let CoreDecl::Contract(c) = decl {
            if c.name == name {
                return Some(c);
            }
        }
    }
    None
}

fn lookup_env(env: &Env, db_idx: u32) -> Result<Rc<RefCell<EnvSlot>>, EvalError> {
    let level = env
        .len()
        .checked_sub(1 + (db_idx as usize))
        .ok_or_else(|| EvalError::InvalidProgram("De Bruijn index out of bounds".to_string()))?;
    Ok(env[level].clone())
}

fn deref_borrow(val: Value) -> Result<Value, EvalError> {
    match val {
        Value::Ref { slot } => {
            let s = slot.borrow();
            if s.moved {
                return Err(EvalError::UseAfterMove("read through borrow of moved binding"));
            }
            Ok(s.value.clone())
        }
        _ => Err(EvalError::InvalidProgram("expected borrow ref<T>".to_string())),
    }
}

fn expect_u64(val: &Value) -> Result<u64, EvalError> {
    match val {
        Value::Int(v) => Ok(*v),
        _ => Err(EvalError::InvalidProgram("expected integer value".to_string())),
    }
}

fn eval_lit(lit: CoreLit) -> Value {
    match lit {
        CoreLit::Unit => Value::Unit,
        CoreLit::Bool(b) => Value::Bool(b),
        CoreLit::Int(v) => Value::Int(v),
        CoreLit::String(s) => Value::String(s),
        CoreLit::Bytes(b) => Value::Bytes(b),
    }
}

fn eval_binop(op: BinOp, lhs: Value, rhs: Value) -> Result<Value, EvalError> {
    match op {
        BinOp::Add => {
            let a = expect_u64(&lhs)?;
            let b = expect_u64(&rhs)?;
            let v = a.checked_add(b).ok_or(EvalError::Trap(TrapKind::IntegerOverflow))?;
            Ok(Value::Int(v))
        }
        BinOp::Sub => {
            let a = expect_u64(&lhs)?;
            let b = expect_u64(&rhs)?;
            let v = a.checked_sub(b).ok_or(EvalError::Trap(TrapKind::IntegerOverflow))?;
            Ok(Value::Int(v))
        }
        BinOp::Mul => {
            let a = expect_u64(&lhs)?;
            let b = expect_u64(&rhs)?;
            let v = a.checked_mul(b).ok_or(EvalError::Trap(TrapKind::IntegerOverflow))?;
            Ok(Value::Int(v))
        }
        BinOp::Div => {
            let a = expect_u64(&lhs)?;
            let b = expect_u64(&rhs)?;
            if b == 0 {
                return Err(EvalError::Trap(TrapKind::DivisionByZero));
            }
            Ok(Value::Int(a / b))
        }
        BinOp::Rem => {
            let a = expect_u64(&lhs)?;
            let b = expect_u64(&rhs)?;
            if b == 0 {
                return Err(EvalError::Trap(TrapKind::DivisionByZero));
            }
            Ok(Value::Int(a % b))
        }
        BinOp::Lt => Ok(Value::Bool(expect_u64(&lhs)? < expect_u64(&rhs)?)),
        BinOp::Le => Ok(Value::Bool(expect_u64(&lhs)? <= expect_u64(&rhs)?)),
        BinOp::Gt => Ok(Value::Bool(expect_u64(&lhs)? > expect_u64(&rhs)?)),
        BinOp::Ge => Ok(Value::Bool(expect_u64(&lhs)? >= expect_u64(&rhs)?)),
        BinOp::Eq => Ok(Value::Bool(lhs == rhs)),
        BinOp::Ne => Ok(Value::Bool(lhs != rhs)),
        BinOp::And => match (lhs, rhs) {
            (Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(a && b)),
            _ => Err(EvalError::InvalidProgram("non-Bool in `&&`".to_string())),
        },
        BinOp::Or => match (lhs, rhs) {
            (Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(a || b)),
            _ => Err(EvalError::InvalidProgram("non-Bool in `||`".to_string())),
        },
    }
}

fn match_pattern(pat: &CorePat, val: &Value, bindings: &mut Vec<Value>) -> bool {
    match pat {
        CorePat::Wildcard => true,
        CorePat::Bind => {
            bindings.push(val.clone());
            true
        }
        CorePat::Lit(lit) => match (lit, val) {
            (CoreLit::Unit, Value::Unit) => true,
            (CoreLit::Bool(a), Value::Bool(b)) => a == b,
            (CoreLit::Int(a), Value::Int(b)) => a == b,
            (CoreLit::String(a), Value::String(b)) => a == b,
            (CoreLit::Bytes(a), Value::Bytes(b)) => a == b,
            _ => false,
        },
        CorePat::Variant {
            enum_name,
            variant,
            args,
        } => match val {
            Value::Variant {
                enum_name: ven,
                variant: vvar,
                args: vargs,
            } if ven == enum_name && vvar == variant && vargs.len() == args.len() => {
                let checkpoint = bindings.len();
                for (sub_p, sub_v) in args.iter().zip(vargs.iter()) {
                    if !match_pattern(sub_p, sub_v, bindings) {
                        bindings.truncate(checkpoint);
                        return false;
                    }
                }
                true
            }
            _ => false,
        },
    }
}

fn is_type_non_copyable(ty: &CoreType) -> bool {
    matches!(
        ty,
        CoreType::Iso(_)
            | CoreType::Cap(_)
            | CoreType::MemoryObject(_)
            | CoreType::Linear(_)
            | CoreType::Endpoint { .. }
            | CoreType::Receiver { .. }
            | CoreType::ChannelPair(_, _)
            | CoreType::SendOutcome { .. }
            | CoreType::RecvOutcome { .. }
            | CoreType::Cont { .. }
    )
}

fn is_value_non_copyable(val: &Value) -> bool {
    match val {
        Value::Iso { .. }
        | Value::Linear { .. }
        | Value::Cap(_)
        | Value::Endpoint { .. }
        | Value::Receiver { .. }
        | Value::Continuation(_) => true,
        Value::Record { fields, .. } => fields.values().any(is_value_non_copyable),
        Value::Variant { args, .. } | Value::List(args) => args.iter().any(is_value_non_copyable),
        _ => false,
    }
}

fn is_runtime_non_copyable(val: &Value, ty: &CoreType) -> bool {
    is_type_non_copyable(ty) || is_value_non_copyable(val)
}

pub fn make_result_ok(v: Value) -> Value {
    Value::Variant {
        enum_name: "Result".to_string(),
        variant: "Ok".to_string(),
        args: vec![v],
    }
}

pub fn make_result_err(e: Value) -> Value {
    Value::Variant {
        enum_name: "Result".to_string(),
        variant: "Err".to_string(),
        args: vec![e],
    }
}

pub fn make_option_some(v: Value) -> Value {
    Value::Variant {
        enum_name: "Option".to_string(),
        variant: "Some".to_string(),
        args: vec![v],
    }
}

pub fn make_option_none() -> Value {
    Value::Variant {
        enum_name: "Option".to_string(),
        variant: "None".to_string(),
        args: Vec::new(),
    }
}
