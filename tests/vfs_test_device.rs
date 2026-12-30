// One controlled block device for the VFS cache and POCO journal tests.
use std::{cell::RefCell, rc::Rc};

mod abi { pub const BLOCK_MAX_SECTORS: usize = 128; }
mod idl { pub mod codec { #[derive(Default)] pub struct Text<const N: usize>; } }
mod sys {
    #[derive(Debug, PartialEq)] pub enum Error { Invalid, NotFound, Peer }
    pub type Result<T> = core::result::Result<T, Error>;
}
mod mem {
    pub struct Pages(Vec<u8>);
    impl Pages {
        pub fn new(size: usize) -> Option<Self> { Some(Self(vec![0; size])) }
        pub fn as_slice(&self) -> &[u8] { &self.0 }
        pub fn as_mut_slice(&mut self) -> &mut [u8] { &mut self.0 }
    }
}
mod time {
    use std::cell::Cell;
    thread_local! { static NOW: Cell<usize> = const { Cell::new(1) }; }
    pub fn uptime_ms() -> usize { NOW.get() }
    pub fn sleep(ms: usize) { NOW.set(NOW.get() + ms); }
}
pub use std::println;
fn device_name(_: usize) -> &'static str { "test" }

#[derive(Default)]
struct Trace {
    writes: Vec<(u64, Vec<u8>)>,
    flushes: usize,
    fail_write: Option<u64>,
    fail_journal_data: bool,
    slow: bool,
    fail_flush: bool,
    changed: bool,
}

mod block {
    use super::{Rc, RefCell, Trace, SECTOR, sys::{Error, Result}, idl::codec::Text};
    pub const MODEL_MAX: usize = 40;
    pub struct Device(pub Rc<RefCell<Trace>>, pub Vec<u8>);
    impl Device {
        pub fn check_returns(&mut self) {}
        pub fn returned(&self) -> bool { false }
        pub fn reattach(&mut self) -> Result<()> { Ok(()) }
        pub fn kind(&self) -> usize { 1 }
        pub fn model(&self) -> Text<MODEL_MAX> { Text }
        pub fn read_only(&self) -> bool { false }
        pub fn sectors(&self) -> u64 { (self.1.len() / SECTOR) as u64 }
        pub fn read(&mut self, at: u64, n: usize) -> Result<&[u8]> {
            if self.0.borrow().changed { self.1[0] = 1; }
            self.1.get(at as usize * SECTOR..(at as usize + n) * SECTOR).ok_or(Error::Invalid)
        }
        pub fn write(&mut self, at: u64, data: &[u8]) -> Result<usize> {
            let mut trace = self.0.borrow_mut();
            if trace.fail_write == Some(at) || (trace.fail_journal_data && data.starts_with(b"effector-journal")) {
                if trace.slow { crate::time::sleep(1_100); }
                return Err(Error::Peer);
            }
            let start = at as usize * SECTOR;
            let n = data.len().min(self.1.len().saturating_sub(start));
            if n == 0 { return Err(Error::Invalid); }
            self.1[start..start + n].copy_from_slice(&data[..n]);
            trace.writes.push((at, data[..n].to_vec()));
            Ok(n / SECTOR)
        }
        pub fn flush(&mut self) -> Result<()> {
            let mut trace = self.0.borrow_mut();
            trace.flushes += 1;
            if trace.fail_flush { Err(Error::Peer) } else { Ok(()) }
        }
    }
}
