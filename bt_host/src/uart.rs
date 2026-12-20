//! A controller on a UART as bt_host's driver sees it (100004-BLT-0016): `H4` turns a byte channel into a
//! `driver::Port`, so the bring-up and the loop run unchanged over it. The channel is the machine's (the kernel's second
//! 16550 channel in bt_hci, a pipe in the tests); the stream is cut by `h4::Deframer`, and events and ACL packets wait
//! in queues of their own until the driver asks for them, as it asks USB's two endpoints.
use crate::driver::{Firmware, Port, PortError};
use crate::h4;

/// What the transport needs of the machine: the line's bytes both ways, never waiting to read, and the rest of a port.
pub trait Channel {
    /// Every byte of `bytes` sent (queued for the line).
    fn write(&mut self, bytes: &[u8]) -> Result<(), PortError>;
    /// The bytes received since the last call, up to `out`'s length; 0 at once when none came.
    fn read(&mut self, out: &mut [u8]) -> Result<usize, PortError>;
    fn now(&mut self) -> u64;
    fn sleep(&mut self, ms: u64);
    fn say(&mut self, line: core::fmt::Arguments);
    fn firmware(&mut self, which: Firmware, out: &mut [u8]) -> Option<usize>;
}

/// Packets kept whole, each after its two length bytes; one that does not fit is lost and counted.
pub struct Queue<const N: usize> { bytes: [u8; N], head: usize, len: usize, pub lost: u32 }

impl<const N: usize> Default for Queue<N> { fn default() -> Self { Self::new() } }

impl<const N: usize> Queue<N> {
    pub const fn new() -> Self { Self { bytes: [0; N], head: 0, len: 0, lost: 0 } }
    pub fn is_empty(&self) -> bool { self.len == 0 }

    pub fn push(&mut self, packet: &[u8]) {
        if self.len + 2 + packet.len() > N { self.lost += 1; return; }
        let n = packet.len() as u16;
        for &b in n.to_le_bytes().iter().chain(packet) { self.bytes[(self.head + self.len) % N] = b; self.len += 1; }
    }

    /// The oldest packet into `out` (as long as the longest pushed); its length.
    pub fn pop(&mut self, out: &mut [u8]) -> Option<usize> {
        if self.len == 0 { return None; }
        let mut take = || { let b = self.bytes[self.head]; self.head = (self.head + 1) % N; self.len -= 1; b };
        let n = u16::from_le_bytes([take(), take()]) as usize;
        for b in out[..n].iter_mut() { *b = take(); }
        Some(n)
    }
}

/// Events waiting: a few command answers and the stack's events of one turn.
pub const EVENT_QUEUE: usize = 4096;
/// ACL packets waiting: four of the BCM43430A1's 1021 data bytes.
pub const ACL_QUEUE: usize = 4 * 1032;
/// Reads of the channel in one turn at most, each of up to `CHUNK` bytes; the turn ends at a read that finds none.
const READS: usize = 32;
const CHUNK: usize = 256;

/// The transport over `channel`.
pub struct H4<C: Channel> {
    pub channel: C,
    pub deframer: h4::Deframer,
    pub events: Queue<EVENT_QUEUE>,
    pub acl: Queue<ACL_QUEUE>,
    out: [u8; 1 + h4::PACKET_MAX],
    started: bool,
}

impl<C: Channel> H4<C> {
    pub fn new(channel: C) -> Self {
        Self { channel, deframer: h4::Deframer::new(), events: Queue::new(), acl: Queue::new(), out: [0; 1 + h4::PACKET_MAX], started: false }
    }

    /// What came on the line, cut into packets and queued by their kind.
    fn pump(&mut self) -> Result<(), PortError> {
        let mut chunk = [0u8; CHUNK];
        for _ in 0..READS {
            let n = self.channel.read(&mut chunk)?.min(CHUNK);
            let now = self.channel.now();
            let (events, acl) = (&mut self.events, &mut self.acl);
            self.deframer.feed(now, &chunk[..n], |kind, p| if kind == h4::EVENT { events.push(p) } else { acl.push(p) });
            if n == 0 { break; }
        }
        Ok(())
    }

    fn send(&mut self, kind: u8, packet: &[u8]) -> Result<(), PortError> {
        if packet.len() > h4::PACKET_MAX { return Err(PortError::Failed); }
        let n = h4::frame(kind, packet, &mut self.out);
        self.channel.write(&self.out[..n])
    }

    /// The transport's losses so far, for the log: bytes skipped, headers rejected, packets stalled, packets lost.
    pub fn losses(&self) -> (u32, u32, u32, u32) {
        let d = &self.deframer;
        (d.skipped, d.rejected, d.stalled, self.events.lost + self.acl.lost)
    }
}

impl<C: Channel> Port for H4<C> {
    fn now(&mut self) -> u64 { self.channel.now() }
    fn sleep(&mut self, ms: u64) { self.channel.sleep(ms) }
    fn command(&mut self, packet: &[u8]) -> Result<(), PortError> { self.send(h4::COMMAND, packet) }
    /// The first call drops what the line held before it, as the first poll of USB's endpoint starts it.
    fn events(&mut self, each: &mut dyn FnMut(&[u8])) -> Result<(), PortError> {
        self.pump()?;
        if !self.started {
            self.started = true;
            self.deframer.restart();
            let mut p = [0u8; h4::ACL_MAX];
            while self.events.pop(&mut p).or_else(|| self.acl.pop(&mut p)).is_some() {}
            return Ok(());
        }
        let mut p = [0u8; 2 + 255];
        while let Some(n) = self.events.pop(&mut p) { each(&p[..n]); }
        Ok(())
    }
    fn acl_in(&mut self, each: &mut dyn FnMut(&[u8])) -> Result<(), PortError> {
        self.pump()?;
        let mut p = [0u8; h4::ACL_MAX];
        while let Some(n) = self.acl.pop(&mut p) { each(&p[..n]); }
        Ok(())
    }
    fn acl_out(&mut self, packet: &[u8]) -> Result<(), PortError> { self.send(h4::ACL, packet) }
    fn say(&mut self, line: core::fmt::Arguments) { self.channel.say(line) }
    fn firmware(&mut self, which: Firmware, out: &mut [u8]) -> Option<usize> { self.channel.firmware(which, out) }
}
