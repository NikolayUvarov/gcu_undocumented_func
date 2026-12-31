//! Pure-Rust in-process POSIX pipe buffer (`pipe` / `pipe2`) with writer/reader reference counts, EOF and `EPIPE`
//! semantics (650-DEV-0002 Phase A).
#![forbid(unsafe_code)]

use alloc::collections::VecDeque;

pub const PIPE_CAPACITY: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipeOutcome {
    Bytes(usize),
    Eof,
    WouldBlock,
    BrokenPipe,
}

pub struct PipeBuffer {
    ring: VecDeque<u8>,
    pub readers: usize,
    pub writers: usize,
}

impl PipeBuffer {
    pub fn new() -> Self {
        Self { ring: VecDeque::with_capacity(1024), readers: 1, writers: 1 }
    }

    pub fn readable_bytes(&self) -> usize {
        self.ring.len()
    }

    pub fn writable_space(&self) -> usize {
        PIPE_CAPACITY.saturating_sub(self.ring.len())
    }

    pub fn poll_readable(&self) -> bool {
        !self.ring.is_empty() || self.writers == 0
    }

    pub fn poll_hup(&self) -> bool {
        self.writers == 0
    }

    pub fn poll_writable(&self) -> bool {
        self.readers == 0 || self.writable_space() > 0
    }

    pub fn read(&mut self, dst: &mut [u8]) -> PipeOutcome {
        if dst.is_empty() {
            return PipeOutcome::Bytes(0);
        }
        if self.ring.is_empty() {
            return if self.writers == 0 { PipeOutcome::Eof } else { PipeOutcome::WouldBlock };
        }
        let take = dst.len().min(self.ring.len());
        for slot in dst.iter_mut().take(take) {
            *slot = self.ring.pop_front().unwrap();
        }
        PipeOutcome::Bytes(take)
    }

    pub fn write(&mut self, src: &[u8]) -> PipeOutcome {
        if self.readers == 0 {
            return PipeOutcome::BrokenPipe;
        }
        if src.is_empty() {
            return PipeOutcome::Bytes(0);
        }
        let room = self.writable_space();
        if room == 0 {
            return PipeOutcome::WouldBlock;
        }
        let take = src.len().min(room);
        self.ring.extend(&src[..take]);
        PipeOutcome::Bytes(take)
    }
}

impl Default for PipeBuffer {
    fn default() -> Self {
        Self::new()
    }
}
