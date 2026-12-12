// Local bounded IPC contracts and RFC 001 §7.5 external operation reconciliation model.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpOutcome<T> {
    NotStarted(String),
    Completed(T),
    OutcomeUnknown { op_id: u64, cause: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReconcileEvidence<T> {
    // RFC 001 §7.5 (v0.4): timeout or disconnect alone NEVER returns exclusive ownership!
    TimeoutOnly,
    DisconnectedOnly,
    ConfirmedNotAccepted,
    ConfirmedCompleted(T),
    FencedAtResource { new_epoch: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReconcileResolution<T> {
    pub outcome: OpOutcome<T>,
    pub exclusive_ownership_returned: bool,
    pub active_epoch: u64,
}

#[derive(Clone, Debug)]
struct UnresolvedRecord {
    cause: String,
    resource_id: u64,
    epoch: u64,
}

#[derive(Clone, Debug)]
pub struct ReconcileTracker {
    max_unresolved: usize,
    unresolved: BTreeMap<u64, UnresolvedRecord>,
}

impl ReconcileTracker {
    pub fn new(max_unresolved: usize) -> Self {
        Self {
            max_unresolved: max_unresolved.max(1),
            unresolved: BTreeMap::new(),
        }
    }

    pub fn unresolved_count(&self) -> usize {
        self.unresolved.len()
    }

    pub fn record_unknown<T>(
        &mut self,
        op_id: u64,
        resource_id: u64,
        epoch: u64,
        cause: impl Into<String>,
    ) -> OpOutcome<T> {
        let cause_s = cause.into();
        self.unresolved.insert(
            op_id,
            UnresolvedRecord {
                cause: cause_s.clone(),
                resource_id,
                epoch,
            },
        );
        OpOutcome::OutcomeUnknown {
            op_id,
            cause: cause_s,
        }
    }

    pub fn can_admit_new_operation(&self) -> bool {
        self.unresolved.len() < self.max_unresolved
    }

    pub fn is_resource_escrowed(&self, resource_id: u64) -> bool {
        self.unresolved.values().any(|r| r.resource_id == resource_id)
    }

    pub fn reconcile<T>(&mut self, op_id: u64, evidence: ReconcileEvidence<T>) -> Option<ReconcileResolution<T>> {
        let rec = self.unresolved.get(&op_id)?.clone();
        match evidence {
            ReconcileEvidence::TimeoutOnly | ReconcileEvidence::DisconnectedOnly => Some(ReconcileResolution {
                outcome: OpOutcome::OutcomeUnknown {
                    op_id,
                    cause: rec.cause,
                },
                exclusive_ownership_returned: false,
                active_epoch: rec.epoch,
            }),
            ReconcileEvidence::ConfirmedNotAccepted => {
                self.unresolved.remove(&op_id);
                Some(ReconcileResolution {
                    outcome: OpOutcome::NotStarted("ConfirmedNotAccepted".to_string()),
                    exclusive_ownership_returned: true,
                    active_epoch: rec.epoch,
                })
            }
            ReconcileEvidence::ConfirmedCompleted(val) => {
                self.unresolved.remove(&op_id);
                Some(ReconcileResolution {
                    outcome: OpOutcome::Completed(val),
                    exclusive_ownership_returned: false,
                    active_epoch: rec.epoch,
                })
            }
            ReconcileEvidence::FencedAtResource { new_epoch } => {
                if new_epoch <= rec.epoch {
                    return Some(ReconcileResolution {
                        outcome: OpOutcome::OutcomeUnknown {
                            op_id,
                            cause: "fencing epoch must strictly exceed prior epoch".to_string(),
                        },
                        exclusive_ownership_returned: false,
                        active_epoch: rec.epoch,
                    });
                }
                self.unresolved.remove(&op_id);
                Some(ReconcileResolution {
                    outcome: OpOutcome::OutcomeUnknown {
                        op_id,
                        cause: "fenced_prior_access_excluded".to_string(),
                    },
                    exclusive_ownership_returned: true,
                    active_epoch: new_epoch,
                })
            }
        }
    }
}
