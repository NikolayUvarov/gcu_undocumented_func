// A733 TWI v101 in DRV mode: R_TWI2's HYM8563 snapshot (205-DRV-0143) and S_TWI0's AXP8191 rail reads (205-KRN-0389),
// each one repeated-START register read; TWI7's ES8389 registers, read the same way or written (205-KRN-0399).
use crate::serve::Engine;
use crate::sunxi_i2c_clients as clients;
use crate::twi::{self, Fault, Regs};

pub const COMPATIBLE: &str = "allwinner,sunxi-twi-v101";
pub const HZ: u32 = 400_000;
pub const SPAN: usize = RX + 4;
const CONTROL: usize = 0x200;
const PACKETS: usize = 0x204;
const TARGET: usize = 0x208;
const FORMAT: usize = 0x20c;
const BUS: usize = 0x210;
const EVENTS: usize = 0x214;
const DMA: usize = 0x218;
const FIFO: usize = 0x21c;
const TX: usize = 0x300;
const RX: usize = 0x304;

const ENABLE: u32 = 1;
// Allow clock stretching on the ACK pulse. The independent poll deadline still bounds each step.
const TIMEOUT_N: u32 = 0xff << 8;
const ACTIVE: u32 = ENABLE | TIMEOUT_N;
const RESET: u32 = 2;
const START: u32 = 1 << 31;
const DONE: u32 = 1;
const ERROR: u32 = 2;
const CLEAR: u32 = (1 << 22) | (1 << 5);
const LINES: u32 = 3 << 6;
const CLOCK: u32 = (1 << 17) | (5 << 8); // 24 MHz / 10 / 6, v101 30% duty.
const LIMIT: usize = 65_536;

type Report = fn(Fault, [u32; 5]);
pub struct Controller<R>(pub R, pub Option<Report>);

impl<R: Regs> Controller<R> {
    // The DRV reset bit needs an explicit release after at least five microseconds.
    fn reset(&mut self) -> Result<(), Fault> {
        self.0.write(EVENTS, 15);
        self.0.write(DMA, 0);
        self.0.write(CONTROL, ACTIVE | RESET);
        let start = self.0.now_ns();
        for _ in 0..LIMIT {
            if self.0.now_ns().wrapping_sub(start) >= 5000 {
                self.0.write(CONTROL, ACTIVE);
                return Ok(());
            }
        }
        self.0.write(CONTROL, 0);
        Err(Fault::Timeout)
    }

    fn wait(&mut self, mut ready: impl FnMut(&mut R) -> Result<bool, Fault>) -> Result<(), Fault> {
        let start = self.0.now_ns();
        for _ in 0..LIMIT {
            if self.0.now_ns().wrapping_sub(start) >= twi::STEP_NS { break; }
            if ready(&mut self.0)? { return Ok(()); }
        }
        Err(Fault::Timeout)
    }

    fn check(r: &mut R) -> Result<u32, Fault> {
        let flags = r.read(EVENTS);
        if flags & ERROR == 0 { return Ok(flags); }
        // On v101 the byte engine can already be idle while DRV still holds the fault.
        let byte = r.read(twi::STAT) & 255;
        let status = if byte == twi::ST_IDLE { (r.read(CONTROL) >> 16) & 255 } else { byte };
        Err(match status {
            0x01 => Fault::Timeout,
            twi::ST_ADDR_W_NACK | twi::ST_ADDR_R_NACK => Fault::AddressNack,
            twi::ST_DATA_W_NACK => Fault::DataNack,
            twi::ST_LOST => Fault::Arbitration,
            status => Fault::Bus(status),
        })
    }

    // The controller reset, its clock set, its FIFOs empty and the bus idle: ready for one packet.
    fn ready(&mut self) -> Result<(), Fault> {
        self.reset()?;
        self.0.write(BUS, CLOCK);
        self.0.write(DMA, 32 << 16); // Full RX threshold, both DMA requests disabled.
        self.0.write(FIFO, CLEAR);
        self.0.write(EVENTS, 15);
        self.wait(|r| Ok(r.read(CONTROL) & (ENABLE | START | RESET) == ENABLE
            && r.read(FIFO) & (CLEAR | 0x3f003f) == 0
            && r.read(BUS) & (0x3ff00 | LINES | 3) == CLOCK | LINES
            && r.read(EVENTS) & (DONE | ERROR) == 0))
    }

    // Idle again after a packet, with no fault that came late.
    fn finished(&mut self) -> Result<(), Fault> {
        self.wait(|r| {
            let idle = r.read(CONTROL) & START == 0 && r.read(BUS) & LINES == LINES
                && r.read(FIFO) & 0x3f003f == 0;
            Self::check(r)?;
            Ok(idle)
        })?;
        self.0.write(EVENTS, 15);
        Ok(())
    }

    // One register byte, then its new value, in one write packet.
    fn write_register(&mut self, address: u8, register: u8, value: u8) -> Result<(), Fault> {
        self.ready()?;
        self.0.write(PACKETS, 1);
        self.0.write(TARGET, (address as u32) << 9);
        self.0.write(FORMAT, 1 << 16 | 1);
        self.0.write(TX, register as u32);
        self.0.write(TX, value as u32);
        self.0.write(CONTROL, ACTIVE | START);
        self.wait(|r| Ok(Self::check(r)? & DONE != 0))?;
        self.finished()
    }

    // One register byte written, then `out.len()` bytes read after a repeated START (at most RTC_BYTES).
    fn read_register(&mut self, address: u8, register: u8, out: &mut [u8]) -> Result<(), Fault> {
        let n = out.len();
        if n == 0 || n > clients::RTC_BYTES { return Err(Fault::Bus(n as u32)); }
        self.ready()?;
        self.0.write(PACKETS, 1);
        self.0.write(TARGET, (address as u32) << 9 | 1 << 8);
        self.0.write(FORMAT, 1 << 16 | n as u32);
        self.0.write(TX, register as u32);
        self.0.write(CONTROL, ACTIVE | START);
        self.wait(|r| {
            let done = Self::check(r)? & DONE != 0;
            let count = (r.read(FIFO) >> 16) & 63;
            if count > n as u32 { return Err(Fault::Bus(count)); }
            Ok(done && count == n as u32)
        })?;
        // Kept apart until the bus is idle again: no partial or unconfirmed bytes reach the caller.
        let mut data = [0u8; clients::RTC_BYTES];
        for b in &mut data[..n] { *b = self.0.read(RX) as u8; }
        self.finished()?;
        out.copy_from_slice(&data[..n]);
        Ok(())
    }
}

impl<R: Regs> Engine for Controller<R> {
    fn transfer(&mut self, address: u8, write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
        let allowed = (address == clients::HYM8563 && clients::snapshot(write, read.len()))
            || (address == clients::AXP8191 && (clients::rails(write, read.len()) || clients::codec_rail(write, read.len())))
            || (address == clients::ES8389 && clients::codec(write, read.len()));
        if !allowed { return Err(Fault::Bus(0)); }
        let done = match *write {
            [register, value] => self.write_register(address, register, value),
            _ => self.read_register(address, write[0], read),
        };
        match done {
            Ok(()) => Ok(()),
            Err(e) => {
                // Preserve the first fault before reset without touching the receive port.
                let report = self.1.take().map(|log| {
                    (log, [CONTROL, BUS, FIFO, EVENTS, twi::STAT].map(|offset| self.0.read(offset)))
                });
                let reset = self.reset();
                if let Some((log, status)) = report { log(e, status); }
                reset?;
                Err(e)
            }
        }
    }

    fn probe(&mut self, _: u8) -> Result<bool, Fault> { Err(Fault::Bus(0)) }
}
