//! The receiver polled: the CIR's FIFO drained into the assembler, frames ended by a gap, by the receiver's packet end
//! or by its silence, and a frame that an overrun cut dropped. No `mind` here: tests/sunxi_ir_host.rs.
use crate::cir::{Bus, Cir, Run};
use crate::decode::{Assembler, Frame};

/// With the receiver idle and no byte for this long, the frame so far is complete.
pub const SILENCE_MS: u64 = 40;

/// What a poll found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event<'a> {
    Frame(Frame<'a>),
    /// The FIFO overran: the frame then on the air is lost.
    Overrun,
}

pub struct Receiver<B: Bus> { pub cir: Cir<B>, assembler: Assembler, last_byte_ms: u64 }

impl<B: Bus> Receiver<B> {
    pub fn new(cir: Cir<B>) -> Self { Receiver { cir, assembler: Assembler::new(), last_byte_ms: 0 } }

    /// Whether nothing is being received: a moment to read a file without the FIFO filling meanwhile.
    pub fn quiet(&self, now_ms: u64) -> bool { !self.assembler.busy() && now_ms.saturating_sub(self.last_byte_ms) >= SILENCE_MS }

    /// Takes what the FIFO holds at `now_ms`; `out` gets each frame ended and each overrun.
    pub fn poll(&mut self, now_ms: u64, out: &mut impl FnMut(Event)) {
        let (cir, assembler) = (&mut self.cir, &mut self.assembler);
        let timing = cir.timing;
        let drained = cir.drain(&mut |run| match run {
            Run::Level { mark, samples } => assembler.feed(mark, timing.micros(samples as u64), &mut |frame| out(Event::Frame(frame))),
            Run::Lost => { assembler.lose(); out(Event::Overrun); }
        });
        if drained.bytes > 0 { self.last_byte_ms = now_ms; }
        let silent = now_ms.saturating_sub(self.last_byte_ms) >= SILENCE_MS;
        if !drained.busy && self.assembler.busy() && (drained.packet_end || silent) {
            self.assembler.end(&mut |frame| out(Event::Frame(frame)));
        }
    }
}
