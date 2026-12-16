// M4 Actors, bounded FIFO mailboxes, single-commit-point `MOVE` transfer, request tickets,
// local session-protocol & cyclic-wait checks, companion `operation_id` audited log contract,
// and hierarchical supervision with epoch fencing, `3`-restarts/60s quarantine, and isolated recoverer reserve.
// NOTE (MC-12.2, MC-12.3, RFC 001 §15): host-bench actor and crash-injection models verify M4 rules
// within stated bounds only and do not attest any MIND Core OS, kernel, or hardware guarantee.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fmt;

use crate::eval::{ActorId, EffectBinding, Value};
use crate::wasm_rt::{AbiLimits, DecodedWasmComponent, WasmQuotas, WasmRuntime, WasmTrap, WASM_PAGE_BYTES};

pub type Epoch = u64;
pub type ResourceId = u64;
pub type TicketId = u64;
pub type OpId = u64;
pub type SupervisorId = u32;
pub type SessionId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActorInstance {
    pub actor_id: ActorId,
    pub epoch: Epoch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActorLifecycle {
    Running,
    Quarantined {
        crashes_in_window: usize,
        last_reason: String,
    },
    TerminatedBySupervisor {
        supervisor: SupervisorId,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReservePool {
    pub fuel: u64,
    pub memory_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorQuota {
    pub fuel_quota: u64,
    pub memory_quota_bytes: usize,
    pub mailbox_capacity: usize,
    pub max_message_bytes: usize,
}

impl Default for ActorQuota {
    fn default() -> Self {
        Self {
            fuel_quota: 50_000,
            memory_quota_bytes: 256 * 1024,
            mailbox_capacity: 8,
            max_message_bytes: 4096,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestartPolicy {
    pub max_restarts: usize,
    pub window_ms: u64,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        // RFC 001 §7.1 / M4 default: 3 restarts within a 60s window before quarantine.
        Self {
            max_restarts: 3,
            window_ms: 60_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtocolError {
    UnknownSession(SessionId),
    InvalidSequence {
        session_id: SessionId,
        current_state: String,
        attempted_op: String,
    },
    CyclicWait {
        cycle: Vec<ActorId>,
    },
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtocolError::UnknownSession(id) => write!(f, "protocol refusal: unknown session {}", id),
            ProtocolError::InvalidSequence {
                session_id,
                current_state,
                attempted_op,
            } => write!(
                f,
                "protocol refusal: invalid operation `{}` in state `{}` on session {} (RFC 001 §7.4, §15.1)",
                attempted_op, current_state, session_id
            ),
            ProtocolError::CyclicWait { cycle } => write!(
                f,
                "protocol refusal: synchronous cyclic wait {:?} refused before deadlock (RFC 001 §7.4, §15.1)",
                cycle
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActorError {
    UnknownSupervisor(SupervisorId),
    UnknownActor(ActorId),
    UnknownTicket(TicketId),
    UnknownResource(ResourceId),
    StaleEpoch {
        actor_id: ActorId,
        expected_epoch: Epoch,
        found_epoch: Epoch,
    },
    ActorNotRunning {
        actor_id: ActorId,
        state: ActorLifecycle,
    },
    ActorQuarantined(ActorId),
    FullQueue {
        target: ActorId,
        capacity: usize,
    },
    MessageTooLarge {
        bytes: usize,
        max_bytes: usize,
    },
    ResourceNotOwnedBySender {
        resource_id: ResourceId,
        sender: ActorInstance,
    },
    UseAfterMove(ResourceId),
    ChildPoolExhausted {
        supervisor: SupervisorId,
    },
    RecovererReserveExhausted {
        supervisor: SupervisorId,
    },
    SupervisorTerminated(SupervisorId),
    Protocol(ProtocolError),
    WasmExecutionTrap {
        actor: ActorInstance,
        trap: WasmTrap,
    },
}

impl fmt::Display for ActorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "M4 actor refusal: {:?}", self)
    }
}

// Explicit failure returned before commit: proves payload ownership stays with sender!
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendMoveError {
    pub error: ActorError,
    pub returned_resource: Option<ResourceId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceLocation {
    OwnedByActor(ActorInstance),
    InMailbox {
        target: ActorInstance,
        ticket_id: TicketId,
    },
    EscrowedUncertain {
        caller: ActorInstance,
        op_id: OpId,
    },
    ConsumedAccounted {
        by: ActorInstance,
    },
    DeadLetterAccounted {
        supervisor: SupervisorId,
        from: ActorInstance,
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackedResource {
    pub id: ResourceId,
    pub tag: String,
    pub payload_bytes: Vec<u8>,
    pub location: ResourceLocation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ticket {
    pub ticket_id: TicketId,
    pub op_id: OpId,
    pub caller: ActorInstance,
    pub target: ActorInstance,
    pub deadline_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpOutcome {
    Pending,
    Completed(Value),
    NotStarted(String),
    OutcomeUnknown { op_id: OpId, cause: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CancelResult {
    CancelledBeforeCommit {
        reclaimed_to_caller: bool,
        resource_id: Option<ResourceId>,
    },
    CancelTooLate {
        outcome: OpOutcome,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailboxEnvelope {
    pub seq: u64,
    pub ticket_id: TicketId,
    pub op_id: OpId,
    pub sender: ActorInstance,
    pub target: ActorInstance,
    pub op_name: String,
    pub payload: Value,
    pub moved_resource: Option<ResourceId>,
    pub byte_len: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DequeuedMessage {
    pub seq: u64,
    pub ticket_id: TicketId,
    pub op_id: OpId,
    pub sender: ActorInstance,
    pub op_name: String,
    pub payload: Value,
    pub acquired_resource: Option<ResourceId>,
}

// Staged pre-commit token representing `Phase 1 (ValidatedPreCommit)` before the atomic mailbox commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedSend {
    pub sender: ActorInstance,
    pub target: ActorInstance,
    pub session_id: Option<SessionId>,
    pub op_name: String,
    pub payload: Value,
    pub moved_resource: Option<ResourceId>,
    pub byte_len: usize,
    pub op_id: OpId,
    pub deadline_ms: u64,
}

// Local session-type state machine (`Open -> Write* -> Commit -> Close`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionProtocol {
    pub name: String,
    pub initial_state: String,
    // `(from_state, op_name) -> next_state`
    pub transitions: BTreeMap<(String, String), String>,
}

impl SessionProtocol {
    pub fn transactional_stream() -> Self {
        let mut transitions = BTreeMap::new();
        transitions.insert(("Idle".to_string(), "Open".to_string()), "Ready".to_string());
        transitions.insert(("Ready".to_string(), "Write".to_string()), "Ready".to_string());
        transitions.insert(
            ("Ready".to_string(), "Commit".to_string()),
            "Committed".to_string(),
        );
        transitions.insert(("Ready".to_string(), "Abort".to_string()), "Closed".to_string());
        transitions.insert(
            ("Committed".to_string(), "Close".to_string()),
            "Closed".to_string(),
        );
        Self {
            name: "TransactionalStream".to_string(),
            initial_state: "Idle".to_string(),
            transitions,
        }
    }

    pub fn next_state(&self, cur: &str, op: &str) -> Option<&str> {
        self.transitions
            .get(&(cur.to_string(), op.to_string()))
            .map(|s| s.as_str())
    }
}

#[derive(Clone, Debug)]
struct SessionInstance {
    protocol: SessionProtocol,
    current_state: String,
}

#[derive(Clone, Debug)]
pub struct SupervisorNode {
    pub id: SupervisorId,
    pub parent: Option<SupervisorId>,
    pub alive: bool,
    // Partitioned reserve: `recoverer_reserve` can NEVER be consumed by child spawning or sibling overload!
    pub recoverer_reserve: ReservePool,
    pub initial_recoverer_reserve: ReservePool,
    pub child_pool_remaining: ReservePool,
    pub recovery_step_cost: ReservePool,
    pub child_actors: BTreeSet<ActorId>,
    pub child_supervisors: BTreeSet<SupervisorId>,
}

#[derive(Clone, Debug)]
pub struct ActorNode {
    pub id: ActorId,
    pub supervisor: SupervisorId,
    pub epoch: Epoch,
    pub lifecycle: ActorLifecycle,
    pub quota: ActorQuota,
    pub fuel_remaining: u64,
    pub memory_used_bytes: usize,
    pub restart_policy: RestartPolicy,
    pub crash_timestamps_ms: VecDeque<u64>,
    pub next_inbox_seq: u64,
    pub mailbox: VecDeque<MailboxEnvelope>,
    pub owned_resources: BTreeSet<ResourceId>,
}

#[derive(Clone, Debug)]
struct TicketRecord {
    ticket: Ticket,
    dequeued_by_target: bool,
    outcome: OpOutcome,
}

pub struct ActorSystem {
    next_sup_id: SupervisorId,
    next_actor_id: ActorId,
    next_resource_id: ResourceId,
    next_ticket_id: TicketId,
    next_session_id: SessionId,
    pub supervisors: BTreeMap<SupervisorId, SupervisorNode>,
    pub actors: BTreeMap<ActorId, ActorNode>,
    pub resources: BTreeMap<ResourceId, TrackedResource>,
    tickets: BTreeMap<TicketId, TicketRecord>,
    sessions: BTreeMap<SessionId, SessionInstance>,
    // Directed synchronous wait-for edges: `waiter -> target_actor`
    wait_edges: BTreeMap<ActorId, (ActorId, TicketId)>,
    // Physical ledgers cross-checked against `self.resources` by `verify_conservation_invariant()`.
    escrow_pool: BTreeSet<ResourceId>,
    consumed_ledger: BTreeSet<ResourceId>,
    dead_letter_ledger: BTreeSet<ResourceId>,
}

impl Default for ActorSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl ActorSystem {
    pub fn new() -> Self {
        Self {
            next_sup_id: 1,
            next_actor_id: 1,
            next_resource_id: 1,
            next_ticket_id: 1,
            next_session_id: 1,
            supervisors: BTreeMap::new(),
            actors: BTreeMap::new(),
            resources: BTreeMap::new(),
            tickets: BTreeMap::new(),
            sessions: BTreeMap::new(),
            wait_edges: BTreeMap::new(),
            escrow_pool: BTreeSet::new(),
            consumed_ledger: BTreeSet::new(),
            dead_letter_ledger: BTreeSet::new(),
        }
    }

    pub fn create_root_supervisor(
        &mut self,
        recoverer_reserve: ReservePool,
        child_pool: ReservePool,
        recovery_step_cost: ReservePool,
    ) -> SupervisorId {
        let id = self.next_sup_id;
        self.next_sup_id += 1;
        self.supervisors.insert(
            id,
            SupervisorNode {
                id,
                parent: None,
                alive: true,
                recoverer_reserve,
                initial_recoverer_reserve: recoverer_reserve,
                child_pool_remaining: child_pool,
                recovery_step_cost,
                child_actors: BTreeSet::new(),
                child_supervisors: BTreeSet::new(),
            },
        );
        id
    }

    pub fn create_child_supervisor(
        &mut self,
        parent: SupervisorId,
        recoverer_reserve: ReservePool,
        child_pool: ReservePool,
        recovery_step_cost: ReservePool,
    ) -> Result<SupervisorId, ActorError> {
        let total_fuel = recoverer_reserve
            .fuel
            .checked_add(child_pool.fuel)
            .ok_or(ActorError::ChildPoolExhausted { supervisor: parent })?;
        let total_mem = recoverer_reserve
            .memory_bytes
            .checked_add(child_pool.memory_bytes)
            .ok_or(ActorError::ChildPoolExhausted { supervisor: parent })?;

        let pnode = self
            .supervisors
            .get_mut(&parent)
            .ok_or(ActorError::UnknownSupervisor(parent))?;
        if !pnode.alive {
            return Err(ActorError::SupervisorTerminated(parent));
        }
        // Carve sub-supervisor budget strictly from parent's `child_pool_remaining`, NEVER `recoverer_reserve`!
        if pnode.child_pool_remaining.fuel < total_fuel
            || pnode.child_pool_remaining.memory_bytes < total_mem
        {
            return Err(ActorError::ChildPoolExhausted { supervisor: parent });
        }
        pnode.child_pool_remaining.fuel -= total_fuel;
        pnode.child_pool_remaining.memory_bytes -= total_mem;

        let id = self.next_sup_id;
        self.next_sup_id += 1;
        pnode.child_supervisors.insert(id);
        self.supervisors.insert(
            id,
            SupervisorNode {
                id,
                parent: Some(parent),
                alive: true,
                recoverer_reserve,
                initial_recoverer_reserve: recoverer_reserve,
                child_pool_remaining: child_pool,
                recovery_step_cost,
                child_actors: BTreeSet::new(),
                child_supervisors: BTreeSet::new(),
            },
        );
        Ok(id)
    }

    pub fn spawn_actor(
        &mut self,
        supervisor: SupervisorId,
        quota: ActorQuota,
        restart_policy: RestartPolicy,
    ) -> Result<ActorInstance, ActorError> {
        let sup = self
            .supervisors
            .get_mut(&supervisor)
            .ok_or(ActorError::UnknownSupervisor(supervisor))?;
        if !sup.alive {
            return Err(ActorError::SupervisorTerminated(supervisor));
        }
        // Deduct child admission strictly from `child_pool_remaining`, leaving `recoverer_reserve` untouched!
        if sup.child_pool_remaining.fuel < quota.fuel_quota
            || sup.child_pool_remaining.memory_bytes < quota.memory_quota_bytes
        {
            return Err(ActorError::ChildPoolExhausted { supervisor });
        }
        sup.child_pool_remaining.fuel -= quota.fuel_quota;
        sup.child_pool_remaining.memory_bytes -= quota.memory_quota_bytes;

        let actor_id = self.next_actor_id;
        self.next_actor_id += 1;
        let epoch: Epoch = 1;
        sup.child_actors.insert(actor_id);
        self.actors.insert(
            actor_id,
            ActorNode {
                id: actor_id,
                supervisor,
                epoch,
                lifecycle: ActorLifecycle::Running,
                quota,
                fuel_remaining: quota.fuel_quota,
                memory_used_bytes: 0,
                restart_policy,
                crash_timestamps_ms: VecDeque::new(),
                next_inbox_seq: 1,
                mailbox: VecDeque::new(),
                owned_resources: BTreeSet::new(),
            },
        );
        Ok(ActorInstance { actor_id, epoch })
    }

    pub fn current_instance(&self, actor_id: ActorId) -> Result<ActorInstance, ActorError> {
        let node = self
            .actors
            .get(&actor_id)
            .ok_or(ActorError::UnknownActor(actor_id))?;
        Ok(ActorInstance {
            actor_id,
            epoch: node.epoch,
        })
    }

    pub fn open_protocol_session(&mut self, protocol: SessionProtocol) -> SessionId {
        let id = self.next_session_id;
        self.next_session_id += 1;
        let init = protocol.initial_state.clone();
        self.sessions.insert(
            id,
            SessionInstance {
                protocol,
                current_state: init,
            },
        );
        id
    }

    pub fn session_state(&self, session_id: SessionId) -> Option<&str> {
        self.sessions
            .get(&session_id)
            .map(|s| s.current_state.as_str())
    }

    // Mint an exclusive affine resource owned initially by `(owner.actor_id, owner.epoch)`.
    pub fn mint_resource(
        &mut self,
        owner: ActorInstance,
        tag: impl Into<String>,
        payload_bytes: Vec<u8>,
    ) -> Result<ResourceId, ActorError> {
        let actor = self
            .actors
            .get_mut(&owner.actor_id)
            .ok_or(ActorError::UnknownActor(owner.actor_id))?;
        if actor.epoch != owner.epoch {
            return Err(ActorError::StaleEpoch {
                actor_id: owner.actor_id,
                expected_epoch: actor.epoch,
                found_epoch: owner.epoch,
            });
        }
        if actor.lifecycle != ActorLifecycle::Running {
            return Err(ActorError::ActorNotRunning {
                actor_id: owner.actor_id,
                state: actor.lifecycle.clone(),
            });
        }
        let id = self.next_resource_id;
        self.next_resource_id += 1;
        actor.owned_resources.insert(id);
        self.resources.insert(
            id,
            TrackedResource {
                id,
                tag: tag.into(),
                payload_bytes,
                location: ResourceLocation::OwnedByActor(owner),
            },
        );
        Ok(id)
    }

    // Explicitly consume an affine resource owned by `owner`, accounting it in `ConsumedAccounted`.
    pub fn consume_resource(
        &mut self,
        owner: ActorInstance,
        resource_id: ResourceId,
    ) -> Result<Vec<u8>, ActorError> {
        let actor = self
            .actors
            .get_mut(&owner.actor_id)
            .ok_or(ActorError::UnknownActor(owner.actor_id))?;
        if actor.epoch != owner.epoch {
            return Err(ActorError::StaleEpoch {
                actor_id: owner.actor_id,
                expected_epoch: actor.epoch,
                found_epoch: owner.epoch,
            });
        }
        if actor.lifecycle != ActorLifecycle::Running {
            return Err(ActorError::ActorNotRunning {
                actor_id: owner.actor_id,
                state: actor.lifecycle.clone(),
            });
        }
        if !actor.owned_resources.remove(&resource_id) {
            return Err(ActorError::UseAfterMove(resource_id));
        }
        let tracked = self
            .resources
            .get_mut(&resource_id)
            .ok_or(ActorError::UnknownResource(resource_id))?;
        tracked.location = ResourceLocation::ConsumedAccounted { by: owner };
        self.consumed_ledger.insert(resource_id);
        Ok(tracked.payload_bytes.clone())
    }

    // Phase 1 (`ValidatedPreCommit`): validates epochs, lifecycles, ownership, protocol sequence,
    // message byte limit, and target mailbox capacity WITHOUT transferring ownership yet.
    #[allow(clippy::too_many_arguments)]
    pub fn stage_move_send(
        &self,
        sender: ActorInstance,
        target: ActorInstance,
        session_id: Option<SessionId>,
        op_name: impl Into<String>,
        payload: Value,
        moved_resource: Option<ResourceId>,
        op_id: OpId,
        deadline_ms: u64,
    ) -> Result<StagedSend, SendMoveError> {
        let op_str = op_name.into();
        let fail = |error: ActorError| SendMoveError {
            error,
            returned_resource: moved_resource,
        };

        let s_node = self
            .actors
            .get(&sender.actor_id)
            .ok_or_else(|| fail(ActorError::UnknownActor(sender.actor_id)))?;
        if s_node.epoch != sender.epoch {
            return Err(fail(ActorError::StaleEpoch {
                actor_id: sender.actor_id,
                expected_epoch: s_node.epoch,
                found_epoch: sender.epoch,
            }));
        }
        if s_node.lifecycle != ActorLifecycle::Running {
            return Err(fail(ActorError::ActorNotRunning {
                actor_id: sender.actor_id,
                state: s_node.lifecycle.clone(),
            }));
        }

        if let Some(rid) = moved_resource {
            if !self.resources.contains_key(&rid) {
                return Err(fail(ActorError::UnknownResource(rid)));
            }
            if !s_node.owned_resources.contains(&rid) {
                return Err(fail(ActorError::ResourceNotOwnedBySender {
                    resource_id: rid,
                    sender,
                }));
            }
        }

        let t_node = self
            .actors
            .get(&target.actor_id)
            .ok_or_else(|| fail(ActorError::UnknownActor(target.actor_id)))?;
        if matches!(t_node.lifecycle, ActorLifecycle::Quarantined { .. }) {
            return Err(fail(ActorError::ActorQuarantined(target.actor_id)));
        }
        if t_node.epoch != target.epoch {
            return Err(fail(ActorError::StaleEpoch {
                actor_id: target.actor_id,
                expected_epoch: t_node.epoch,
                found_epoch: target.epoch,
            }));
        }
        if t_node.lifecycle != ActorLifecycle::Running {
            return Err(fail(ActorError::ActorNotRunning {
                actor_id: target.actor_id,
                state: t_node.lifecycle.clone(),
            }));
        }

        if let Some(sid) = session_id {
            let sess = self
                .sessions
                .get(&sid)
                .ok_or_else(|| fail(ActorError::Protocol(ProtocolError::UnknownSession(sid))))?;
            if sess
                .protocol
                .next_state(&sess.current_state, &op_str)
                .is_none()
            {
                return Err(fail(ActorError::Protocol(ProtocolError::InvalidSequence {
                    session_id: sid,
                    current_state: sess.current_state.clone(),
                    attempted_op: op_str,
                })));
            }
        }

        let res_bytes = moved_resource
            .and_then(|rid| self.resources.get(&rid))
            .map(|r| r.payload_bytes.len())
            .unwrap_or(0);
        let byte_len = estimate_value_wire_bytes(&payload) + res_bytes + op_str.len();
        if byte_len > t_node.quota.max_message_bytes {
            return Err(fail(ActorError::MessageTooLarge {
                bytes: byte_len,
                max_bytes: t_node.quota.max_message_bytes,
            }));
        }
        if t_node.mailbox.len() >= t_node.quota.mailbox_capacity {
            return Err(fail(ActorError::FullQueue {
                target: target.actor_id,
                capacity: t_node.quota.mailbox_capacity,
            }));
        }

        Ok(StagedSend {
            sender,
            target,
            session_id,
            op_name: op_str,
            payload,
            moved_resource,
            byte_len,
            op_id,
            deadline_ms,
        })
    }

    // Phase 2 (`CommittedInMailbox`): SINGLE ATOMIC COMMIT POINT for `MOVE` transfer!
    // Re-verifies preconditions in case a crash/enqueue intervened between staging and commit,
    // then atomically removes `ResourceId` from sender, advances session state, and enqueues into target's FIFO mailbox.
    pub fn commit_staged_send(&mut self, staged: StagedSend) -> Result<Ticket, SendMoveError> {
        let verified = self.stage_move_send(
            staged.sender,
            staged.target,
            staged.session_id,
            staged.op_name,
            staged.payload,
            staged.moved_resource,
            staged.op_id,
            staged.deadline_ms,
        )?;

        let ticket_id = self.next_ticket_id;
        self.next_ticket_id += 1;

        if let Some(sid) = verified.session_id {
            let sess = self.sessions.get_mut(&sid).expect("verified session");
            let next = sess
                .protocol
                .next_state(&sess.current_state, &verified.op_name)
                .expect("verified transition")
                .to_string();
            sess.current_state = next;
        }

        if let Some(rid) = verified.moved_resource {
            let s_node = self
                .actors
                .get_mut(&verified.sender.actor_id)
                .expect("verified sender");
            let removed = s_node.owned_resources.remove(&rid);
            debug_assert!(removed);
            let tracked = self.resources.get_mut(&rid).expect("verified resource");
            tracked.location = ResourceLocation::InMailbox {
                target: verified.target,
                ticket_id,
            };
        }

        let t_node = self
            .actors
            .get_mut(&verified.target.actor_id)
            .expect("verified target");
        let seq = t_node.next_inbox_seq;
        t_node.next_inbox_seq += 1;
        t_node.mailbox.push_back(MailboxEnvelope {
            seq,
            ticket_id,
            op_id: verified.op_id,
            sender: verified.sender,
            target: verified.target,
            op_name: verified.op_name,
            payload: verified.payload,
            moved_resource: verified.moved_resource,
            byte_len: verified.byte_len,
        });

        let ticket = Ticket {
            ticket_id,
            op_id: verified.op_id,
            caller: verified.sender,
            target: verified.target,
            deadline_ms: verified.deadline_ms,
        };
        self.tickets.insert(
            ticket_id,
            TicketRecord {
                ticket: ticket.clone(),
                dequeued_by_target: false,
                outcome: OpOutcome::Pending,
            },
        );
        Ok(ticket)
    }

    // Convenience wrapper executing `stage_move_send` + `commit_staged_send`.
    #[allow(clippy::too_many_arguments)]
    pub fn send_move(
        &mut self,
        sender: ActorInstance,
        target: ActorInstance,
        session_id: Option<SessionId>,
        op_name: impl Into<String>,
        payload: Value,
        moved_resource: Option<ResourceId>,
        op_id: OpId,
        deadline_ms: u64,
    ) -> Result<Ticket, SendMoveError> {
        let staged = self.stage_move_send(
            sender,
            target,
            session_id,
            op_name,
            payload,
            moved_resource,
            op_id,
            deadline_ms,
        )?;
        self.commit_staged_send(staged)
    }

    // Phase 3 (`ReceiverOwned`): atomic dequeue commit transferring exclusive resource ownership into receiver.
    pub fn dequeue_next(
        &mut self,
        receiver: ActorInstance,
    ) -> Result<Option<DequeuedMessage>, ActorError> {
        let r_node = self
            .actors
            .get_mut(&receiver.actor_id)
            .ok_or(ActorError::UnknownActor(receiver.actor_id))?;
        if r_node.epoch != receiver.epoch {
            return Err(ActorError::StaleEpoch {
                actor_id: receiver.actor_id,
                expected_epoch: r_node.epoch,
                found_epoch: receiver.epoch,
            });
        }
        if r_node.lifecycle != ActorLifecycle::Running {
            return Err(ActorError::ActorNotRunning {
                actor_id: receiver.actor_id,
                state: r_node.lifecycle.clone(),
            });
        }

        let Some(env) = r_node.mailbox.pop_front() else {
            return Ok(None);
        };
        if let Some(rid) = env.moved_resource {
            r_node.owned_resources.insert(rid);
            if let Some(tracked) = self.resources.get_mut(&rid) {
                tracked.location = ResourceLocation::OwnedByActor(receiver);
            }
        }
        if let Some(trec) = self.tickets.get_mut(&env.ticket_id) {
            trec.dequeued_by_target = true;
        }
        Ok(Some(DequeuedMessage {
            seq: env.seq,
            ticket_id: env.ticket_id,
            op_id: env.op_id,
            sender: env.sender,
            op_name: env.op_name,
            payload: env.payload,
            acquired_resource: env.moved_resource,
        }))
    }

    // Reply to a request ticket, fencing replies from a stale responder epoch (`ActorError::StaleEpoch`).
    pub fn reply_ticket(
        &mut self,
        responder: ActorInstance,
        ticket_id: TicketId,
        reply: Value,
    ) -> Result<(), ActorError> {
        let r_node = self
            .actors
            .get(&responder.actor_id)
            .ok_or(ActorError::UnknownActor(responder.actor_id))?;
        if r_node.epoch != responder.epoch {
            return Err(ActorError::StaleEpoch {
                actor_id: responder.actor_id,
                expected_epoch: r_node.epoch,
                found_epoch: responder.epoch,
            });
        }

        let trec = self
            .tickets
            .get_mut(&ticket_id)
            .ok_or(ActorError::UnknownTicket(ticket_id))?;
        if trec.ticket.target.actor_id != responder.actor_id {
            return Err(ActorError::UnknownTicket(ticket_id));
        }
        if trec.ticket.target.epoch != responder.epoch {
            return Err(ActorError::StaleEpoch {
                actor_id: responder.actor_id,
                expected_epoch: responder.epoch,
                found_epoch: trec.ticket.target.epoch,
            });
        }
        if matches!(trec.outcome, OpOutcome::Pending | OpOutcome::OutcomeUnknown { .. }) {
            trec.outcome = OpOutcome::Completed(reply);
        }
        self.clear_wait_on_ticket(ticket_id);
        Ok(())
    }

    pub fn ticket_outcome(&self, ticket_id: TicketId) -> Result<&OpOutcome, ActorError> {
        let trec = self
            .tickets
            .get(&ticket_id)
            .ok_or(ActorError::UnknownTicket(ticket_id))?;
        Ok(&trec.outcome)
    }

    // Cancellation at the commit boundary (`RFC 001 §7.2, §7.5, §15.1`):
    // - Before target dequeue (`CommittedInMailbox`): removes envelope, reclaims resource to live caller
    //   (or dead-letter if caller crashed/restarted), resolves ticket to `NotStarted("CancelledBeforeCommit")`.
    // - After target dequeue (`ReceiverOwned`): NEVER revokes exclusive ownership from receiver;
    //   returns `CancelTooLate` and marks unresolved ticket `OutcomeUnknown`.
    pub fn cancel_ticket(&mut self, ticket_id: TicketId) -> Result<CancelResult, ActorError> {
        let (caller, target, op_id, dequeued, cur_outcome) = {
            let trec = self
                .tickets
                .get(&ticket_id)
                .ok_or(ActorError::UnknownTicket(ticket_id))?;
            (
                trec.ticket.caller,
                trec.ticket.target,
                trec.ticket.op_id,
                trec.dequeued_by_target,
                trec.outcome.clone(),
            )
        };

        self.clear_wait_on_ticket(ticket_id);

        if !matches!(cur_outcome, OpOutcome::Pending) {
            return Ok(CancelResult::CancelTooLate {
                outcome: cur_outcome,
            });
        }

        if !dequeued {
            // Envelope may still sit in target's FIFO mailbox: remove it atomically!
            let mut extracted_res: Option<ResourceId> = None;
            let mut found_in_queue = false;
            if let Some(t_node) = self.actors.get_mut(&target.actor_id) {
                if t_node.epoch == target.epoch {
                    if let Some(pos) = t_node
                        .mailbox
                        .iter()
                        .position(|e| e.ticket_id == ticket_id)
                    {
                        let env = t_node.mailbox.remove(pos).unwrap();
                        extracted_res = env.moved_resource;
                        found_in_queue = true;
                    }
                }
            }

            if found_in_queue {
                let mut reclaimed_to_caller = false;
                if let Some(rid) = extracted_res {
                    let caller_alive_same_epoch = self
                        .actors
                        .get(&caller.actor_id)
                        .map(|a| a.epoch == caller.epoch && a.lifecycle == ActorLifecycle::Running)
                        .unwrap_or(false);
                    if caller_alive_same_epoch {
                        self.actors
                            .get_mut(&caller.actor_id)
                            .unwrap()
                            .owned_resources
                            .insert(rid);
                        self.resources.get_mut(&rid).unwrap().location =
                            ResourceLocation::OwnedByActor(caller);
                        reclaimed_to_caller = true;
                    } else {
                        let sup_id = self
                            .actors
                            .get(&caller.actor_id)
                            .map(|a| a.supervisor)
                            .unwrap_or(1);
                        self.route_to_dead_letter(
                            rid,
                            sup_id,
                            caller,
                            "CallerDeadOnPreCommitCancel",
                        );
                    }
                }
                let trec = self.tickets.get_mut(&ticket_id).unwrap();
                trec.outcome = OpOutcome::NotStarted("CancelledBeforeCommit".to_string());
                return Ok(CancelResult::CancelledBeforeCommit {
                    reclaimed_to_caller,
                    resource_id: extracted_res,
                });
            }
        }

        // Message already dequeued by receiver (`Phase 3`): receiver keeps exclusive ownership!
        let trec = self.tickets.get_mut(&ticket_id).unwrap();
        if matches!(trec.outcome, OpOutcome::Pending) {
            trec.outcome = OpOutcome::OutcomeUnknown {
                op_id,
                cause: "CancelledAfterCommit".to_string(),
            };
        }
        Ok(CancelResult::CancelTooLate {
            outcome: trec.outcome.clone(),
        })
    }

    pub fn expire_ticket_deadline(
        &mut self,
        ticket_id: TicketId,
        now_ms: u64,
    ) -> Result<OpOutcome, ActorError> {
        let deadline = self
            .tickets
            .get(&ticket_id)
            .ok_or(ActorError::UnknownTicket(ticket_id))?
            .ticket
            .deadline_ms;
        if now_ms >= deadline {
            let _ = self.cancel_ticket(ticket_id)?;
        }
        Ok(self.tickets[&ticket_id].outcome.clone())
    }

    // Register a synchronous wait (`waiter` blocking on `ticket_id -> target`), rejecting any wait-graph cycle!
    pub fn begin_sync_wait(
        &mut self,
        waiter: ActorInstance,
        ticket_id: TicketId,
    ) -> Result<(), ActorError> {
        let w_node = self
            .actors
            .get(&waiter.actor_id)
            .ok_or(ActorError::UnknownActor(waiter.actor_id))?;
        if w_node.epoch != waiter.epoch {
            return Err(ActorError::StaleEpoch {
                actor_id: waiter.actor_id,
                expected_epoch: w_node.epoch,
                found_epoch: waiter.epoch,
            });
        }
        let trec = self
            .tickets
            .get(&ticket_id)
            .ok_or(ActorError::UnknownTicket(ticket_id))?;
        let target_id = trec.ticket.target.actor_id;

        // Walk `target_id -> ...` in `self.wait_edges` to detect `target_id ->+ waiter.actor_id`!
        let mut path = vec![waiter.actor_id, target_id];
        if target_id == waiter.actor_id {
            return Err(ActorError::Protocol(ProtocolError::CyclicWait {
                cycle: path,
            }));
        }
        let mut cur = target_id;
        let mut visited = BTreeSet::new();
        visited.insert(target_id);
        while let Some(&(next_actor, _)) = self.wait_edges.get(&cur) {
            path.push(next_actor);
            if next_actor == waiter.actor_id {
                return Err(ActorError::Protocol(ProtocolError::CyclicWait {
                    cycle: path,
                }));
            }
            if !visited.insert(next_actor) {
                break;
            }
            cur = next_actor;
        }

        self.wait_edges.insert(waiter.actor_id, (target_id, ticket_id));
        Ok(())
    }

    fn clear_wait_on_ticket(&mut self, ticket_id: TicketId) {
        self.wait_edges.retain(|_, (_, tid)| *tid != ticket_id);
    }

    fn route_to_dead_letter(
        &mut self,
        rid: ResourceId,
        supervisor: SupervisorId,
        from: ActorInstance,
        reason: &str,
    ) {
        if let Some(tracked) = self.resources.get_mut(&rid) {
            tracked.location = ResourceLocation::DeadLetterAccounted {
                supervisor,
                from,
                reason: reason.to_string(),
            };
        }
        self.dead_letter_ledger.insert(rid);
    }

    // Simulate a rogue child exhausting 100% of its own CPU fuel and memory quota, then crashing.
    // Proves sibling overload NEVER consumes a single byte or fuel unit of `recoverer_reserve`!
    pub fn overload_and_crash_actor(
        &mut self,
        actor_id: ActorId,
        now_ms: u64,
    ) -> Result<ActorLifecycle, ActorError> {
        {
            let node = self
                .actors
                .get_mut(&actor_id)
                .ok_or(ActorError::UnknownActor(actor_id))?;
            node.fuel_remaining = 0;
            node.memory_used_bytes = node.quota.memory_quota_bytes;
        }
        self.crash_actor(actor_id, now_ms, "ChildQuotaOverload")
    }

    // Crash an actor at `now_ms`, charge cleanup strictly to its supervisor's `recoverer_reserve`,
    // drain all owned & queued resources into `DeadLetterAccounted`, bump `epoch`,
    // and either restart cleanly (`<= max_restarts` in `window_ms`) or transition to `Quarantined`!
    pub fn crash_actor(
        &mut self,
        actor_id: ActorId,
        now_ms: u64,
        reason: impl Into<String>,
    ) -> Result<ActorLifecycle, ActorError> {
        let reason_str = reason.into();
        let sup_id = self
            .actors
            .get(&actor_id)
            .ok_or(ActorError::UnknownActor(actor_id))?
            .supervisor;

        // Deduct bounded cleanup cost from `recoverer_reserve`!
        {
            let sup = self
                .supervisors
                .get_mut(&sup_id)
                .ok_or(ActorError::UnknownSupervisor(sup_id))?;
            if !sup.alive {
                return Err(ActorError::SupervisorTerminated(sup_id));
            }
            if sup.recoverer_reserve.fuel < sup.recovery_step_cost.fuel
                || sup.recoverer_reserve.memory_bytes < sup.recovery_step_cost.memory_bytes
            {
                return Err(ActorError::RecovererReserveExhausted { supervisor: sup_id });
            }
            sup.recoverer_reserve.fuel -= sup.recovery_step_cost.fuel;
            sup.recoverer_reserve.memory_bytes -= sup.recovery_step_cost.memory_bytes;
        }

        self.wait_edges
            .retain(|waiter, (target, _)| *waiter != actor_id && *target != actor_id);

        let (old_instance, owned_to_drain, queued_to_drain, new_lifecycle) = {
            let node = self.actors.get_mut(&actor_id).unwrap();
            let old_inst = ActorInstance {
                actor_id,
                epoch: node.epoch,
            };
            let owned: Vec<ResourceId> = node.owned_resources.iter().copied().collect();
            node.owned_resources.clear();
            let queued: Vec<MailboxEnvelope> = node.mailbox.drain(..).collect();

            // Always bump epoch to fence any in-flight tickets, capabilities, or late replies!
            node.epoch += 1;

            // Sliding restart window check (`RestartPolicy { max_restarts: 3, window_ms: 60_000 }`).
            let cutoff = now_ms.saturating_sub(node.restart_policy.window_ms);
            while let Some(&oldest) = node.crash_timestamps_ms.front() {
                if oldest < cutoff {
                    node.crash_timestamps_ms.pop_front();
                } else {
                    break;
                }
            }
            node.crash_timestamps_ms.push_back(now_ms);
            let crashes_in_window = node.crash_timestamps_ms.len();

            if crashes_in_window <= node.restart_policy.max_restarts {
                node.lifecycle = ActorLifecycle::Running;
                node.fuel_remaining = node.quota.fuel_quota;
                node.memory_used_bytes = 0;
            } else {
                node.lifecycle = ActorLifecycle::Quarantined {
                    crashes_in_window,
                    last_reason: reason_str.clone(),
                };
                node.fuel_remaining = 0;
                node.memory_used_bytes = 0;
            }
            (old_inst, owned, queued, node.lifecycle.clone())
        };

        for rid in owned_to_drain {
            self.route_to_dead_letter(rid, sup_id, old_instance, &reason_str);
        }
        for env in queued_to_drain {
            if let Some(rid) = env.moved_resource {
                self.route_to_dead_letter(rid, sup_id, old_instance, "TargetCrashedWithQueuedMsg");
            }
            if let Some(trec) = self.tickets.get_mut(&env.ticket_id) {
                if matches!(trec.outcome, OpOutcome::Pending) {
                    trec.outcome = OpOutcome::NotStarted("TargetCrashedBeforeDequeue".to_string());
                }
            }
        }
        // Any still-Pending ticket that was ALREADY dequeued by `old_instance` before crashing becomes `OutcomeUnknown`!
        for trec in self.tickets.values_mut() {
            if trec.ticket.target == old_instance
                && trec.dequeued_by_target
                && matches!(trec.outcome, OpOutcome::Pending)
            {
                trec.outcome = OpOutcome::OutcomeUnknown {
                    op_id: trec.ticket.op_id,
                    cause: "TargetCrashedAfterDequeue".to_string(),
                };
            }
        }

        Ok(new_lifecycle)
    }

    // Supervisor failure propagation: deterministically terminates supervisor, all child actors,
    // and all descendant sub-supervisors, accounting every live resource into `DeadLetterAccounted`!
    pub fn fail_supervisor(&mut self, root_sup: SupervisorId) -> Result<(), ActorError> {
        if !self.supervisors.contains_key(&root_sup) {
            return Err(ActorError::UnknownSupervisor(root_sup));
        }
        let mut queue = VecDeque::new();
        queue.push_back(root_sup);

        while let Some(sup_id) = queue.pop_front() {
            let (children_actors, children_sups) = {
                let sup = self.supervisors.get_mut(&sup_id).unwrap();
                sup.alive = false;
                (
                    sup.child_actors.iter().copied().collect::<Vec<_>>(),
                    sup.child_supervisors.iter().copied().collect::<Vec<_>>(),
                )
            };
            for sub in children_sups {
                queue.push_back(sub);
            }
            for aid in children_actors {
                self.wait_edges
                    .retain(|waiter, (target, _)| *waiter != aid && *target != aid);
                let (old_inst, owned, queued) = {
                    let node = self.actors.get_mut(&aid).unwrap();
                    let old_inst = ActorInstance {
                        actor_id: aid,
                        epoch: node.epoch,
                    };
                    let owned: Vec<ResourceId> = node.owned_resources.iter().copied().collect();
                    node.owned_resources.clear();
                    let queued: Vec<MailboxEnvelope> = node.mailbox.drain(..).collect();
                    node.epoch += 1;
                    node.lifecycle = ActorLifecycle::TerminatedBySupervisor { supervisor: sup_id };
                    node.fuel_remaining = 0;
                    node.memory_used_bytes = 0;
                    (old_inst, owned, queued)
                };
                for rid in owned {
                    self.route_to_dead_letter(rid, sup_id, old_inst, "SupervisorTerminated");
                }
                for env in queued {
                    if let Some(rid) = env.moved_resource {
                        self.route_to_dead_letter(
                            rid,
                            sup_id,
                            old_inst,
                            "SupervisorTerminatedQueued",
                        );
                    }
                    if let Some(trec) = self.tickets.get_mut(&env.ticket_id) {
                        if matches!(trec.outcome, OpOutcome::Pending) {
                            trec.outcome =
                                OpOutcome::NotStarted("SupervisorTerminated".to_string());
                        }
                    }
                }
                for trec in self.tickets.values_mut() {
                    if trec.ticket.target == old_inst
                        && trec.dequeued_by_target
                        && matches!(trec.outcome, OpOutcome::Pending)
                    {
                        trec.outcome = OpOutcome::OutcomeUnknown {
                            op_id: trec.ticket.op_id,
                            cause: "SupervisorTerminatedAfterDequeue".to_string(),
                        };
                    }
                }
            }
        }
        Ok(())
    }

    // Execute a compiled M3 WebAssembly component export as one non-reentrant supervised actor turn!
    // Maps the actor's supervised `ActorQuota` directly to `WasmQuotas`; on a Wasm resource/fault trap,
    // triggers supervised crash handling (`crash_actor`).
    #[allow(clippy::too_many_arguments)]
    pub fn execute_wasm_actor_turn(
        &mut self,
        wasm_rt: &mut WasmRuntime,
        comp: &DecodedWasmComponent,
        instance: ActorInstance,
        export_name: &str,
        args: &[Value],
        bindings: &HashMap<String, EffectBinding>,
        now_ms: u64,
    ) -> Result<Value, ActorError> {
        let quota = {
            let node = self
                .actors
                .get(&instance.actor_id)
                .ok_or(ActorError::UnknownActor(instance.actor_id))?;
            if node.epoch != instance.epoch {
                return Err(ActorError::StaleEpoch {
                    actor_id: instance.actor_id,
                    expected_epoch: node.epoch,
                    found_epoch: instance.epoch,
                });
            }
            if node.lifecycle != ActorLifecycle::Running {
                return Err(ActorError::ActorNotRunning {
                    actor_id: instance.actor_id,
                    state: node.lifecycle.clone(),
                });
            }
            node.quota
        };

        let max_pages = ((quota.memory_quota_bytes + WASM_PAGE_BYTES - 1) / WASM_PAGE_BYTES)
            .max(1) as u32;
        let wq = WasmQuotas {
            fuel: quota.fuel_quota,
            max_memory_pages: max_pages,
            max_heap_bytes: quota.memory_quota_bytes,
            max_call_depth: 1024,
            abi_limits: AbiLimits::default(),
        };

        match wasm_rt.invoke_export(comp, instance.actor_id, export_name, args, bindings, wq) {
            Ok(val) => Ok(val),
            Err(trap) => {
                let _ = self.crash_actor(instance.actor_id, now_ms, format!("WasmTrap::{:?}", trap))?;
                Err(ActorError::WasmExecutionTrap {
                    actor: instance,
                    trap,
                })
            }
        }
    }

    // Global ownership conservation verifier (`RFC 001 §7.3, §15 M4, §15.1`):
    // Independently scans every actor table, every FIFO mailbox, escrow, consumed ledger, and dead-letter ledger
    // to prove `live_owners <= 1` (`0` dual-owner states) and `total_occurrences == 1` (`0` unaccounted payload loss).
    pub fn verify_conservation_invariant(&self) -> Result<(), String> {
        for (&rid, tracked) in &self.resources {
            let mut actor_owners: Vec<ActorInstance> = Vec::new();
            let mut mailbox_holders: Vec<(ActorInstance, TicketId)> = Vec::new();

            for node in self.actors.values() {
                if node.owned_resources.contains(&rid) {
                    actor_owners.push(ActorInstance {
                        actor_id: node.id,
                        epoch: node.epoch,
                    });
                }
                for env in &node.mailbox {
                    if env.moved_resource == Some(rid) {
                        mailbox_holders.push((
                            ActorInstance {
                                actor_id: node.id,
                                epoch: node.epoch,
                            },
                            env.ticket_id,
                        ));
                    }
                }
            }

            let live_owners = actor_owners.len() + mailbox_holders.len();
            if live_owners > 1 {
                return Err(format!(
                    "CONSERVATION VIOLATION (dual ownership): resource {} has {} live holders (actors={:?}, mailboxes={:?})",
                    rid, live_owners, actor_owners, mailbox_holders
                ));
            }

            let in_escrow = usize::from(self.escrow_pool.contains(&rid));
            let in_consumed = usize::from(self.consumed_ledger.contains(&rid));
            let in_dead = usize::from(self.dead_letter_ledger.contains(&rid));
            let total = live_owners + in_escrow + in_consumed + in_dead;
            if total != 1 {
                return Err(format!(
                    "CONSERVATION VIOLATION (unaccounted loss or duplicate ledger): resource {} total={} (live={}, escrow={}, consumed={}, dead={})",
                    rid, total, live_owners, in_escrow, in_consumed, in_dead
                ));
            }

            match &tracked.location {
                ResourceLocation::OwnedByActor(inst) => {
                    if actor_owners.as_slice() != [*inst] {
                        return Err(format!(
                            "ledger mismatch on resource {}: expected OwnedByActor({:?}), found {:?}",
                            rid, inst, actor_owners
                        ));
                    }
                }
                ResourceLocation::InMailbox { target, ticket_id } => {
                    if mailbox_holders.as_slice() != [(*target, *ticket_id)] {
                        return Err(format!(
                            "ledger mismatch on resource {}: expected InMailbox({:?}, {}), found {:?}",
                            rid, target, ticket_id, mailbox_holders
                        ));
                    }
                }
                ResourceLocation::EscrowedUncertain { .. } => {
                    if in_escrow != 1 {
                        return Err(format!("ledger mismatch on escrowed resource {}", rid));
                    }
                }
                ResourceLocation::ConsumedAccounted { .. } => {
                    if in_consumed != 1 {
                        return Err(format!("ledger mismatch on consumed resource {}", rid));
                    }
                }
                ResourceLocation::DeadLetterAccounted { .. } => {
                    if in_dead != 1 {
                        return Err(format!("ledger mismatch on dead-letter resource {}", rid));
                    }
                }
            }
        }
        Ok(())
    }
}

fn estimate_value_wire_bytes(v: &Value) -> usize {
    match v {
        Value::Unit => 1,
        Value::Bool(_) => 2,
        Value::Int(_) => 9,
        Value::String(s) => 5 + s.len(),
        Value::Bytes(b) => 5 + b.len(),
        Value::List(xs) => 5 + xs.iter().map(estimate_value_wire_bytes).sum::<usize>(),
        Value::Record { name, fields } => {
            9 + name.len()
                + fields
                    .iter()
                    .map(|(k, fv)| 4 + k.len() + estimate_value_wire_bytes(fv))
                    .sum::<usize>()
        }
        Value::Variant {
            enum_name,
            variant,
            args,
        } => {
            13 + enum_name.len()
                + variant.len()
                + args.iter().map(estimate_value_wire_bytes).sum::<usize>()
        }
        _ => 9,
    }
}

// =========================================================================
// Companion Audited Log Contract (`mind:restricted-log-v2`)
// Closes RFC 001 §16 line 478 for §12's restricted logging scenario!
// =========================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogReceipt {
    pub seq: u64,
    pub deduplicated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogRefusal {
    DeniedPrefix,
    Revoked,
    QuotaExceeded,
    TooLarge,
    FullQueue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuditedAppendOutcome {
    Completed(LogReceipt),
    NotStarted(LogRefusal),
    OutcomeUnknown { op_id: OpId },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReconcileStatus {
    Committed(LogReceipt),
    ConfirmedNotStarted,
}

pub struct AuditedLogService {
    pub required_prefix: String,
    pub max_msg_bytes: usize,
    pub max_calls: usize,
    pub mailbox_capacity: usize,
    pub max_dedup_entries: usize,
    pub revoked: bool,
    calls_committed: usize,
    next_seq: u64,
    in_flight_queue: usize,
    dedup_order: VecDeque<(ActorId, OpId)>,
    dedup_table: HashMap<(ActorId, OpId), u64>,
    pub committed_entries: Vec<(u64, ActorId, OpId, String)>,
}

impl AuditedLogService {
    pub fn new(
        required_prefix: impl Into<String>,
        max_msg_bytes: usize,
        max_calls: usize,
        mailbox_capacity: usize,
        max_dedup_entries: usize,
    ) -> Self {
        Self {
            required_prefix: required_prefix.into(),
            max_msg_bytes,
            max_calls,
            mailbox_capacity,
            max_dedup_entries: max_dedup_entries.max(1),
            revoked: false,
            calls_committed: 0,
            next_seq: 1,
            in_flight_queue: 0,
            dedup_order: VecDeque::new(),
            dedup_table: HashMap::new(),
            committed_entries: Vec::new(),
        }
    }

    // Submit an append with explicit `op_id` and optional simulated reply-drop fault after commit!
    pub fn submit_append(
        &mut self,
        caller: ActorId,
        op_id: OpId,
        msg: &str,
        drop_reply_after_commit: bool,
    ) -> AuditedAppendOutcome {
        // 1. Idempotent deduplication check BEFORE charging quota or appending a duplicate line!
        if let Some(&existing_seq) = self.dedup_table.get(&(caller, op_id)) {
            return AuditedAppendOutcome::Completed(LogReceipt {
                seq: existing_seq,
                deduplicated: true,
            });
        }

        // 2. Pre-commit adapter & mailbox validation: any failure here proves `NotStarted`!
        if self.revoked {
            return AuditedAppendOutcome::NotStarted(LogRefusal::Revoked);
        }
        if msg.len() > self.max_msg_bytes {
            return AuditedAppendOutcome::NotStarted(LogRefusal::TooLarge);
        }
        if !msg.starts_with(&self.required_prefix) {
            return AuditedAppendOutcome::NotStarted(LogRefusal::DeniedPrefix);
        }
        if self.in_flight_queue >= self.mailbox_capacity {
            return AuditedAppendOutcome::NotStarted(LogRefusal::FullQueue);
        }
        if self.calls_committed >= self.max_calls {
            return AuditedAppendOutcome::NotStarted(LogRefusal::QuotaExceeded);
        }

        // 3. Commit point: append once and record `(caller, op_id) -> seq` in bounded dedup ring.
        self.calls_committed += 1;
        let seq = self.next_seq;
        self.next_seq += 1;
        self.committed_entries
            .push((seq, caller, op_id, msg.to_string()));

        if self.dedup_order.len() >= self.max_dedup_entries {
            if let Some(evicted) = self.dedup_order.pop_front() {
                self.dedup_table.remove(&evicted);
            }
        }
        self.dedup_order.push_back((caller, op_id));
        self.dedup_table.insert((caller, op_id), seq);

        // 4. If transport / reply delivery drops AFTER commit, return `OutcomeUnknown { op_id }`!
        if drop_reply_after_commit {
            AuditedAppendOutcome::OutcomeUnknown { op_id }
        } else {
            AuditedAppendOutcome::Completed(LogReceipt {
                seq,
                deduplicated: false,
            })
        }
    }

    pub fn reconcile(&self, caller: ActorId, op_id: OpId) -> ReconcileStatus {
        match self.dedup_table.get(&(caller, op_id)) {
            Some(&seq) => ReconcileStatus::Committed(LogReceipt {
                seq,
                deduplicated: true,
            }),
            None => ReconcileStatus::ConfirmedNotStarted,
        }
    }
}
