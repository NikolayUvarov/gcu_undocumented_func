//! What a session has sealed and TCP has not taken yet (000-NET-0142): kept here, so no call waits in the service.
use alloc::vec::Vec;

/// A further record is taken while no more than this is held, so at most one record above it.
pub const ROOM: usize = 4096;

#[derive(Default)]
pub struct Held { bytes: Vec<u8>, given: usize }

impl Held {
    pub const fn new() -> Self { Self { bytes: Vec::new(), given: 0 } }
    pub fn len(&self) -> usize { self.bytes.len() - self.given }
    pub fn room(&self) -> bool { self.len() <= ROOM }
    /// More than its client's records alone can come to: a peer that keeps asking for answers and takes none.
    pub fn crowded(&self) -> bool { self.len() > 4 * ROOM }
    pub fn put(&mut self, sealed: &[u8]) {
        self.bytes.drain(..self.given);
        self.given = 0;
        self.bytes.extend_from_slice(sealed);
    }
    /// Gives `take` pieces of up to `most` bytes until it takes none; whether nothing is held any more.
    pub fn give<E>(&mut self, most: usize, mut take: impl FnMut(&[u8]) -> Result<usize, E>) -> Result<bool, E> {
        while self.given < self.bytes.len() {
            let end = self.bytes.len().min(self.given + most);
            let taken = take(&self.bytes[self.given..end])?.min(end - self.given);
            if taken == 0 { return Ok(false); }
            self.given += taken;
        }
        // A served chain can be long: its memory goes back with its last byte.
        if self.given > 4 * ROOM { self.bytes = Vec::new(); } else { self.bytes.clear(); }
        self.given = 0;
        Ok(true)
    }
}
