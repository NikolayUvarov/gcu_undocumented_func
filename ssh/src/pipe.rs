//! The bytes of a connection whose side is taken in steps (265-NET-0111, 265-NET-0114): it does no I/O and never waits.
use crate::{Error, Io};
use alloc::vec::Vec;

/// The connection's bytes, moved by the caller: what came and the transport did not take yet, and what it is to send.
#[derive(Default)]
pub struct Pipe { pub incoming: Vec<u8>, pub outgoing: Vec<u8>, pub ended: bool }

impl Io for Pipe {
    fn send(&mut self, data: &[u8]) -> Result<(), Error> { self.outgoing.extend_from_slice(data); Ok(()) }
    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, Error> {
        if self.incoming.is_empty() { return if self.ended { Ok(0) } else { Err(Error::Again) }; }
        let n = buffer.len().min(self.incoming.len());
        buffer[..n].copy_from_slice(&self.incoming[..n]);
        self.incoming.drain(..n);
        Ok(n)
    }
}
