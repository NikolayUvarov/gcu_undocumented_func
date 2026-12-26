// JLQ UART1 in PIO mode, already clocked and configured by the board owner. See docs/boards/poco-c40-bluetooth.md.
use bt_host::driver::{Firmware, Port, PortError};
use bt_host::uart::{Channel, H4};
use bt_host::hci;

const DATA: usize = 0;
const IER: usize = 4;
const LCR: usize = 12;
const MCR: usize = 16;
const LSR: usize = 20;
const MSR: usize = 24;
const CTS: u32 = 0x10;
const EMPTY: u32 = 0x20;
const READY: u32 = 1;
const ERRORS: u32 = 0x9e;
const TX_MS: u64 = 100;
const RX_MS: u64 = 2_000;

fn expired(start: u64, now: u64, limit: u64) -> bool {
    !matches!(now.checked_sub(start), Some(ms) if ms < limit)
}

pub trait Uart {
    fn read32(&mut self, offset: usize) -> u32;
    fn transmit(&mut self, byte: u8);
    fn now(&mut self) -> u64;
    fn wait_ms(&mut self, ms: u64);
}

struct Pio<U>(U);
impl<U: Uart> Pio<U> {
    fn status(&mut self) -> Result<u32, PortError> {
        let status = self.0.read32(LSR);
        if status & ERRORS != 0 { return Err(PortError::Failed); }
        Ok(status)
    }
}

impl<U: Uart> Channel for Pio<U> {
    fn write(&mut self, bytes: &[u8]) -> Result<(), PortError> {
        let since = self.0.now();
        let mut remaining = TX_MS;
        for &byte in bytes {
            loop {
                if self.0.read32(LCR) != 3 { return Err(PortError::Failed); }
                // The reply cannot start before the last byte of this one command leaves the host.
                let status = self.status()?;
                if status & READY != 0 { return Err(PortError::Failed); }
                if remaining == 0 || expired(since, self.0.now(), TX_MS) { return Err(PortError::Failed); }
                if status & EMPTY != 0 {
                    let modem = self.0.read32(MSR);
                    if modem == u32::MAX { return Err(PortError::Failed); }
                    if modem & CTS != 0 { break; }
                }
                remaining -= 1;
                self.0.wait_ms(1);
            }
            if expired(since, self.0.now(), TX_MS) { return Err(PortError::Failed); }
            self.0.transmit(byte);
        }
        Ok(())
    }
    fn read(&mut self, out: &mut [u8]) -> Result<usize, PortError> {
        let mut count = 0;
        for byte in out.iter_mut().take(16) {
            if self.status()? & READY == 0 { break; }
            // With DLAB set, DATA would read the divisor instead of the receive FIFO.
            if self.0.read32(LCR) != 3 { return Err(PortError::Failed); }
            let value = self.0.read32(DATA);
            if value == u32::MAX { return Err(PortError::Failed); }
            *byte = value as u8;
            count += 1;
        }
        Ok(count)
    }
    fn now(&mut self) -> u64 { self.0.now() }
    fn sleep(&mut self, ms: u64) { self.0.wait_ms(ms) }
    fn say(&mut self, _: core::fmt::Arguments) {}
    fn firmware(&mut self, _: Firmware, _: &mut [u8]) -> Option<usize> { None }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Configuration, Busy, Line, Reply, Timeout }

// One diagnostic command, no controller reset, patch, address, discovery or pairing.
pub fn version(mut uart: impl Uart) -> Result<hci::Version, Error> {
    if uart.read32(LCR) != 3 || uart.read32(IER) != 0 || uart.read32(MCR) & !9 != 0x22 { return Err(Error::Configuration); }
    let mut port = H4::new(Pio(uart));
    if port.channel.status().map_err(|_| Error::Line)? & READY != 0 { return Err(Error::Busy); }
    port.events(&mut |_| {}).map_err(|_| Error::Line)?;
    if port.losses() != (0, 0, 0, 0) { return Err(Error::Busy); }
    let mut packet = [0; 3];
    let n = hci::command(hci::READ_LOCAL_VERSION, &[], &mut packet);
    port.command(&packet[..n]).map_err(|_| Error::Line)?;
    let start = port.now();
    for _ in 0..RX_MS {
        if expired(start, port.now(), RX_MS) { break; }
        let mut answer = None;
        port.events(&mut |p| {
            answer = Some(match p {
                [hci::EV_COMMAND_COMPLETE, 12, _, 1, 16, result @ ..] if answer.is_none() && result.len() == 9 =>
                    hci::Version::parse(result).ok_or(Error::Reply),
                _ => Err(Error::Reply),
            });
        }).map_err(|_| Error::Line)?;
        if port.losses() != (0, 0, 0, 0) || !port.acl.is_empty() { return Err(Error::Reply); }
        if let Some(result) = answer {
            if port.deframer.open() || port.channel.status().map_err(|_| Error::Line)? & READY != 0 { return Err(Error::Reply); }
            if expired(start, port.now(), RX_MS) { break; }
            return result;
        }
        if expired(start, port.now(), RX_MS) { break; }
        port.sleep(1);
    }
    Err(Error::Timeout)
}
