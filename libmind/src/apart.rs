//! A file read by a worker that has its bytes and nothing else (259-APP-0335, MC-11.11): whatever a file does to the one
//! that reads it, the program's files, clipboard and window are out of its reach. The program asks for a worker with
//! `request_note::more::WORKER`; the worker is a copy of it.
//!
//! The worker says how long its answer is, gets room for so much, fills it and ends. The program looks at the answer only
//! then, when nobody can change it any more, and trusts it no more than the file.
use crate::abi::{CAP_READ, CAP_WRITE, ERR_TIMEOUT};
use crate::ipc::{self, Endpoint, Message};
use crate::mem::{Mapping, Pages};
use crate::process::{self, Exit};
use crate::sys::Error;

// The worker's capabilities: the file's bytes, the way back, and the room for its answer.
const INPUT: usize = 9;
const BACK: usize = 10;
const ROOM: usize = 11;
// How a worker ends that wrote its whole answer. One that breaks off ends another way: a panic's code is 0.
const WHOLE: u32 = 0x57_4844;
const PAGE: usize = 4096;
// How long a stopped worker is waited for: its place is free only when it is gone.
const GONE_MS: u32 = 2000;

/// Bytes in memory of their own: a file's, which can be lent to a worker, or its answer.
pub struct Bytes { pages: Pages, length: usize }

impl Bytes {
    /// Room for a file's bytes; None: there is no memory for them.
    pub fn new(length: usize) -> Option<Self> {
        let mut pages = Pages::new(length.checked_add(8)?.checked_next_multiple_of(PAGE)?)?;
        // The worker gets whole pages: how many of the bytes are the file's stands at their end.
        *pages.as_mut_slice().last_chunk_mut()? = (length as u64).to_le_bytes();
        Some(Self { pages, length })
    }
    pub fn as_slice(&self) -> &[u8] { &self.pages.as_slice()[..self.length] }
    pub fn as_mut_slice(&mut self) -> &mut [u8] { &mut self.pages.as_mut_slice()[..self.length] }
}

/// What a worker makes of a file.
pub trait Answer {
    /// So many bytes.
    fn length(&self) -> usize;
    /// Written into just as many.
    fn put(&self, out: &mut [u8]);
}

/// At the start of `main`: a worker reads the file with `read`, answers and ends here; in the program itself nothing
/// happens. `read` gets the program's question and the bytes.
pub fn serve<A: Answer>(read: impl FnOnce(u64, &[u8]) -> A) {
    let Some((_, question)) = process::worker() else { return };
    let _ = answered(question, read);
    process::exit()
}
fn answered<A: Answer>(question: u64, read: impl FnOnce(u64, &[u8]) -> A) -> Option<()> {
    let input = Mapping::new(INPUT).ok()?;
    let (bytes, length) = input.as_slice().split_last_chunk::<8>()?;
    let answer = read(question, bytes.get(..u64::from_le_bytes(*length) as usize)?);
    let length = answer.length();
    if !Endpoint(BACK).call(&Message::new(length, 0), ROOM).ok()?.cap_received { return None; }
    let mut room = Mapping::new(ROOM).ok()?;
    answer.put(room.as_mut_slice().get_mut(..length)?);
    process::exit_with(WHOLE)
}

/// Why there is no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// No worker was started: the program may have none, or there is no place for one.
    None(Error),
    /// There was not enough memory for the worker or its answer.
    Memory,
    /// It ended before it answered whole.
    Broken(Exit),
}

/// A worker that reads; dropped before it answered, it is stopped.
pub struct Reader { pid: u64, back: Endpoint, room: Option<Bytes>, /** There was no memory for its answer. */ short: bool, ended: bool }

impl Reader {
    /// Starts one that is asked `question` about the bytes, which it can read only.
    pub fn start(bytes: &Bytes, question: u64) -> Result<Self, Lost> {
        let none = |error| if matches!(error, Error::NoMemory) { Lost::Memory } else { Lost::None(error) };
        let whole = bytes.pages.share().map_err(none)?;
        let lent = ipc::mint(whole, CAP_READ, 0, 0);
        let _ = ipc::drop_cap(whole);
        let lent = lent.map_err(none)?;
        let started = Endpoint::create().and_then(|back| {
            let started = process::start_worker(question, 0, &[process::grant(INPUT, lent, CAP_READ), process::grant(BACK, back.0, CAP_WRITE)]);
            if started.is_err() { let _ = ipc::drop_cap(back.0); }
            Ok(Self { pid: started?, back, room: None, short: false, ended: false })
        });
        let _ = ipc::drop_cap(lent);
        let reader = started.map_err(none)?;
        // Without its notice nothing would say that it ended.
        process::watch(reader.pid, reader.back).map_err(none)?;
        Ok(reader)
    }

    pub fn pid(&self) -> u64 { self.pid }

    /// Waits for its answer, `ms` milliseconds at most (0: until something comes of it); None: it still reads.
    pub fn wait(&mut self, ms: u32) -> Option<Result<Bytes, Lost>> {
        let received = match self.back.recv_timeout(0, ms) {
            Ok(received) => received,
            Err(Error::Other(ERR_TIMEOUT)) => return None,
            Err(error) => return Some(Err(Lost::None(error))),
        };
        if let Some(exit) = received.exit {
            self.ended = true;
            return Some(match (Exit::from_reason(exit.reason), self.room.take()) {
                (Exit::Code(WHOLE), Some(answer)) => Ok(answer),
                (Exit::Memory, _) => Err(Lost::Memory),
                _ if self.short => Err(Lost::Memory),
                (exit, _) => Err(Lost::Broken(exit)),
            });
        }
        if received.is_call {
            // It asks once; one that asks again gets nothing, and has no answer then.
            let asked = self.room.take().is_none();
            let room = if asked { Pages::new(received.data[0].max(1)).map(|pages| Bytes { pages, length: received.data[0] }) } else { None };
            self.short |= asked && room.is_none();
            let lent = room.as_ref().and_then(|room| room.pages.share().ok());
            let _ = ipc::reply(&lent.map_or(Message::new(0, 0), |lent| Message::new(0, 0).with_cap(lent, CAP_READ | CAP_WRITE)));
            if let Some(lent) = lent { let _ = ipc::drop_cap(lent); }
            self.room = room;
        }
        None
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        if !self.ended && crate::control::kill(self.pid).is_ok() { while self.back.recv_timeout(0, GONE_MS).is_ok_and(|received| received.exit.is_none()) {} }
        let _ = ipc::drop_cap(self.back.0);
    }
}
