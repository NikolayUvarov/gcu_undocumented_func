//! The NVMe driver's queue (nvme/src/queue.rs, 000-DRV-0174) against a model of a controller: its doorbells, its
//! completion queue with phase and command identifier, and answers that come as late as a test says. A model, not a
//! controller (MC-12.1).
#![allow(dead_code)]
#[path = "../nvme/src/queue.rs"]
mod queue;

use queue::{Controller, Queue, Unanswered, COMMAND_NS, ENTRIES, FAILED, FLUSH_NS, SPIN_NS};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

const SQ: usize = 0x2000; const CQ: usize = 0x3000; const MS: u64 = 1_000_000;

// `takes`: how long each command to come takes, None for one never answered (a fast answer once it is empty); `status`
// and `identifier`: what a completion says instead of success and the command's own identifier.
struct Model {
    now: Cell<u64>, csts: Cell<u32>, takes: VecDeque<Option<u64>>, status: u32, identifier: Option<u16>,
    entries: Vec<[u32; 16]>, waiting: RefCell<Vec<(u64, [u32; 4])>>, completions: RefCell<[[u32; 4]; ENTRIES as usize]>,
    tail: Cell<usize>, phase: Cell<bool>, seen: [[u32; 16]; ENTRIES as usize], bells: Vec<(usize, u32)>, sleeps: Cell<u32>,
}

impl Model {
    fn new() -> Self {
        Model { now: Cell::new(7 * MS), csts: Cell::new(1), takes: VecDeque::new(), status: 0, identifier: None, entries: vec![], waiting: RefCell::new(vec![]),
                completions: RefCell::new([[0; 4]; ENTRIES as usize]), tail: Cell::new(0), phase: Cell::new(true), seen: [[0; 16]; ENTRIES as usize], bells: vec![], sleeps: Cell::new(0) }
    }
    // Time passes, and the answers due by then are written, in the order they end.
    fn pass(&self, ns: u64) {
        self.now.set(self.now.get() + ns);
        let mut waiting = self.waiting.borrow_mut();
        waiting.sort_by_key(|&(at, _)| at);
        while waiting.first().is_some_and(|&(at, _)| at <= self.now.get()) {
            let (_, mut answer) = waiting.remove(0);
            answer[3] |= (self.phase.get() as u32) << 16;
            self.completions.borrow_mut()[self.tail.get()] = answer;
            self.tail.set((self.tail.get() + 1) % ENTRIES as usize);
            if self.tail.get() == 0 { self.phase.set(!self.phase.get()); }
        }
    }
    // CC.EN 0 and 1: every command ended, the queues zeroed by the driver.
    fn stop_and_start(&mut self) {
        self.waiting.borrow_mut().clear();
        *self.completions.borrow_mut() = [[0; 4]; ENTRIES as usize];
        self.tail.set(0); self.phase.set(true); self.csts.set(1);
    }
}

impl Controller for Model {
    fn status(&self) -> u32 { self.csts.get() }
    fn ring(&mut self, doorbell: usize, value: u32) {
        self.bells.push((doorbell, value));
        if doorbell != 0x1008 { return; } // queue 1's submission tail, at a stride of 4
        let entry = self.seen[(value as usize + ENTRIES as usize - 1) % ENTRIES as usize];
        self.entries.push(entry);
        if let Some(takes) = self.takes.pop_front().unwrap_or(Some(20_000)) {
            let identifier = self.identifier.unwrap_or((entry[0] >> 16) as u16);
            self.waiting.borrow_mut().push((self.now.get() + takes, [entry[10], 0, 0, self.status << 17 | identifier as u32])); // dword 0: the LBA asked for
        }
    }
    fn put(&mut self, at: usize, entry: &[u32; 16]) { assert!((SQ..SQ + 1024).contains(&at) && at % 64 == 0, "{at:#x}"); self.seen[(at - SQ) / 64] = *entry; }
    fn completion(&mut self, at: usize) -> [u32; 4] { self.pass(1_000); self.completions.borrow()[(at - CQ) / 16] }
    fn now_ns(&self) -> u64 { self.now.get() }
    fn sleep(&self) { self.sleeps.set(self.sleeps.get() + 1); self.pass(MS); }
}

fn read(lba: u32) -> [u32; 16] { let mut entry = [0; 16]; (entry[0], entry[1], entry[10]) = (0x02, 1, lba); entry }
fn fresh() -> Queue { Queue::new(1, SQ, CQ, 4) }

#[test]
fn commands_are_answered_in_turn_round_the_queue() {
    let (mut on, mut queue) = (Model::new(), fresh());
    for lba in 0..5 * ENTRIES as u32 + 3 {
        let (status, lba_read) = queue.ask(&mut on, read(lba), COMMAND_NS).unwrap();
        assert_eq!((status >> 17, lba_read), (0, lba));
    }
    assert!(on.entries.iter().enumerate().all(|(i, e)| e[0] == 0x02 | (i as u32) << 16), "each its own identifier over the opcode");
    assert_eq!(on.bells[..4], [(0x1008, 1), (0x100C, 1), (0x1008, 2), (0x100C, 2)], "the tail for a command, the head for its completion");
    assert_eq!(on.sleeps.get(), 0, "an answer within {SPIN_NS} ns is polled for");
}

#[test]
fn a_late_answer_is_never_the_next_commands() {
    let (mut on, mut queue) = (Model::new(), fresh());
    assert!(queue.ask(&mut on, read(1), COMMAND_NS).is_ok());
    on.takes = [Some(COMMAND_NS + 5 * MS), Some(3_600_000 * MS)].into();
    let start = on.now.get();
    assert_eq!(queue.ask(&mut on, read(100), COMMAND_NS), Err(Unanswered::Late));
    assert!((COMMAND_NS..COMMAND_NS + 2 * MS).contains(&(on.now.get() - start)));
    // Even with no stop between them the completion for LBA 100, which comes now, is not taken for LBA 200's.
    assert_eq!(queue.ask(&mut on, read(200), COMMAND_NS), Err(Unanswered::Another));
}

#[test]
fn after_a_stop_the_commands_are_answered_again() {
    let (mut on, mut queue) = (Model::new(), fresh());
    for turn in 0..40 {
        on.takes = [Some(20_000), None].into();
        assert_eq!(queue.ask(&mut on, read(turn), COMMAND_NS).map(|a| a.1), Ok(turn));
        assert_eq!(queue.ask(&mut on, read(1000), COMMAND_NS), Err(Unanswered::Late));
        on.stop_and_start();
        queue = fresh();
        for lba in 0..turn { assert_eq!(queue.ask(&mut on, read(lba), COMMAND_NS).map(|a| a.1), Ok(lba)); }
    }
}

#[test]
fn a_flush_has_its_own_longer_deadline() {
    let (mut on, mut queue) = (Model::new(), fresh());
    let mut flush = [0; 16];
    flush[1] = 1;
    on.takes = [Some(25_000 * MS), Some(25_000 * MS)].into();
    assert!(queue.ask(&mut on, flush, FLUSH_NS).is_ok(), "a cache that takes 25 s to write");
    assert!(on.sleeps.get() > 1000, "waited for between sleeps");
    assert_eq!(queue.ask(&mut on, read(0), COMMAND_NS), Err(Unanswered::Late));
}

#[test]
fn a_failed_or_missing_controller_is_not_waited_for() {
    for csts in [1 | FAILED, u32::MAX] {
        let (mut on, mut queue) = (Model::new(), fresh());
        (on.takes, on.csts) = ([None].into(), Cell::new(csts));
        let start = on.now.get();
        assert_eq!(queue.ask(&mut on, read(0), COMMAND_NS), Err(Unanswered::Failed));
        assert!(on.now.get() - start < SPIN_NS + 2 * MS);
    }
}

#[test]
fn a_refusal_is_an_answer_and_the_queue_goes_on() {
    let (mut on, mut queue) = (Model::new(), fresh());
    on.status = 0x281; // a media error: type 2, code 81h
    assert_eq!(queue.ask(&mut on, read(0), COMMAND_NS).map(|a| a.0 >> 17), Ok(0x281));
    on.status = 0;
    assert_eq!(queue.ask(&mut on, read(9), COMMAND_NS).map(|a| (a.0 >> 17, a.1)), Ok((0, 9)));
}

#[test]
fn an_identifier_is_not_used_again_for_65535_commands_and_never_ffff() {
    let (mut on, mut queue) = (Model::new(), fresh());
    for _ in 0..65_537 { queue.ask(&mut on, read(3), COMMAND_NS).unwrap(); }
    let ids: Vec<u16> = on.entries.iter().map(|e| (e[0] >> 16) as u16).collect();
    assert!(!ids.contains(&u16::MAX));
    assert_eq!((ids[65_534], ids[65_535], ids[65_536]), (65_534, 0, 1));
}
