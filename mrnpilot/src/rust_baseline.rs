#![forbid(unsafe_code)]
// Idiomatic `#![no_std]` + `alloc` Rust baseline for the M6 cognitive-plane orchestrator and
// bounded supervisor (`404-MRN-0012`), implementing the exact same pure integer/ADT routing,
// attenuated `Log` capability policy, and 3-restarts/window supervision scenario as
// `mrnpilot/marain_src/{orchestrator,supervisor}.mrn`.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogError {
    Denied,
    Revoked,
    QuotaExceeded,
    TooLarge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteKind {
    LocalNnd(u64),
    SummarizeFirst(u64),
    RejectBudget(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaleEpochError {
    pub expected_epoch: u64,
    pub found_epoch: u64,
}

pub struct RustLogCap {
    owner: u32,
    generation: u32,
    revoked: bool,
    prefix: &'static str,
    max_message_bytes: usize,
    max_calls: u32,
    used_calls: u32,
}

impl RustLogCap {
    pub fn new(
        owner: u32,
        generation: u32,
        prefix: &'static str,
        max_message_bytes: usize,
        max_calls: u32,
    ) -> Self {
        Self {
            owner,
            generation,
            revoked: false,
            prefix,
            max_message_bytes,
            max_calls,
            used_calls: 0,
        }
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    pub fn revoke(&mut self) {
        self.revoked = true;
    }

    pub fn reset_quota(&mut self, max_calls: u32) {
        self.max_calls = max_calls;
        self.used_calls = 0;
    }

    pub fn write(&mut self, caller: u32, expected_gen: u32, msg: &str, sink: &mut Vec<String>) -> Result<(), LogError> {
        if self.owner != caller || self.generation != expected_gen {
            return Err(LogError::Denied);
        }
        if self.revoked {
            return Err(LogError::Revoked);
        }
        if msg.len() > self.max_message_bytes {
            return Err(LogError::TooLarge);
        }
        if self.used_calls >= self.max_calls {
            return Err(LogError::QuotaExceeded);
        }
        self.used_calls += 1;
        sink.push(format!("{}{}", self.prefix, msg));
        Ok(())
    }
}

pub fn classify_route(prompt_tokens: u64, max_budget: u64) -> RouteKind {
    if prompt_tokens > max_budget {
        RouteKind::RejectBudget(prompt_tokens - max_budget)
    } else if prompt_tokens.saturating_mul(2) > max_budget {
        RouteKind::SummarizeFirst(max_budget - prompt_tokens)
    } else {
        RouteKind::LocalNnd(max_budget - prompt_tokens)
    }
}

pub fn fast_route_pure(step_id: u64, prompt_tokens: u64, max_budget: u64, model_rev: u64) -> u64 {
    match classify_route(prompt_tokens, max_budget) {
        RouteKind::LocalNnd(headroom) => step_id * 100_000 + model_rev * 1_000 + headroom * 10 + 1,
        RouteKind::SummarizeFirst(headroom) => step_id * 100_000 + model_rev * 1_000 + headroom * 10 + 2,
        RouteKind::RejectBudget(excess) => step_id * 100_000 + model_rev * 1_000 + excess * 10 + 3,
    }
}

pub fn plan_cognitive_turn(
    step_id: u64,
    prompt_tokens: u64,
    max_budget: u64,
    model_rev: u64,
    cap: &mut RustLogCap,
    caller: u32,
    expected_gen: u32,
    sink: &mut Vec<String>,
) -> Result<u64, LogError> {
    let route = classify_route(prompt_tokens, max_budget);
    let audit_msg = match route {
        RouteKind::LocalNnd(_) => "route=local_nnd",
        RouteKind::SummarizeFirst(_) => "route=summarize_first",
        RouteKind::RejectBudget(_) => "route=reject_over_budget",
    };
    cap.write(caller, expected_gen, audit_msg, sink)?;
    Ok(fast_route_pure(step_id, prompt_tokens, max_budget, model_rev))
}

pub struct RustBoundedSupervisor {
    pub max_restarts: u64,
    pub crashes_in_window: u64,
    pub active_epoch: u64,
    pub quarantined: bool,
    pub child_fuel_pool: u64,
    pub recoverer_fuel_reserve: u64,
    pub recoverer_mem_reserve_bytes: usize,
}

impl RustBoundedSupervisor {
    pub fn new(max_restarts: u64, child_fuel_pool: u64, recoverer_fuel_reserve: u64, recoverer_mem_reserve_bytes: usize) -> Self {
        Self {
            max_restarts,
            crashes_in_window: 0,
            active_epoch: 1,
            quarantined: false,
            child_fuel_pool,
            recoverer_fuel_reserve,
            recoverer_mem_reserve_bytes,
        }
    }

    pub fn absorb_child_fault(&mut self, child_fuel_burned: u64) {
        self.child_fuel_pool = self.child_fuel_pool.saturating_sub(child_fuel_burned);
        self.crashes_in_window += 1;
    }

    pub fn evaluate_restart(
        &mut self,
        cap: &mut RustLogCap,
        caller: u32,
        expected_gen: u32,
        sink: &mut Vec<String>,
    ) -> Result<u64, LogError> {
        if self.crashes_in_window <= self.max_restarts {
            cap.write(caller, expected_gen, "supervisor=restart_admitted", sink)?;
            self.active_epoch += 1;
            Ok(self.active_epoch)
        } else {
            cap.write(caller, expected_gen, "supervisor=actor_quarantined", sink)?;
            self.quarantined = true;
            Ok(0)
        }
    }

    pub fn fence_epoch(&self, msg_epoch: u64) -> Result<(), StaleEpochError> {
        if self.quarantined || msg_epoch != self.active_epoch {
            return Err(StaleEpochError {
                expected_epoch: self.active_epoch,
                found_epoch: msg_epoch,
            });
        }
        Ok(())
    }
}
