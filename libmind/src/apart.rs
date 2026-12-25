//! What comes from outside, read by a worker that has its bytes and nothing else (259-APP-0335, 267-APP-0336, MC-11.11):
//! whatever a file does to the one that reads it, the program's files, clipboard and window are out of its reach. The
//! program asks for a worker with `request_note::more::WORKER`; the worker is a copy of it.
//!
//! It answers a question about the bytes, then waits for the next one. It says how long its answer is, gets room for so
//! much and fills it; the room is taken from it before the program looks there, so nobody can change it any more, and
//! the program trusts it no more than the file. Pieces of a file too large to be lent it asks the program for.
use crate::abi::{CAP_READ, CAP_WRITE, ERR_TIMEOUT};
use crate::ipc::{self, Endpoint, Message};
use crate::mem::{Mapping, Pages};
use crate::process::{self, Exit};
use crate::sys::Error;

// The worker's capabilities: the bytes, the way back, the room for its answer, and the piece of the file it asked for.
const INPUT: usize = 9;
const BACK: usize = 10;
const ROOM: usize = 11;
const PIECE: usize = 12;
// What it calls back for, in the second word: its next question, once it has answered; room for so many bytes; a piece
// of the file from a place on, as long as the bits above say.
const NEXT: usize = 0;
const SPACE: usize = 1;
const READ: usize = 2;
const LONG: u32 = 8;
const PAGE: usize = 4096;
/// The longest piece of a file handed over at a time.
const MOST: usize = 64 << 10;
// How long a stopped worker is waited for: its place is free only when it is gone.
const GONE_MS: u32 = 2000;

/// Bytes in memory of their own, which can be lent to a worker: a file's, or its answer.
pub struct Bytes { pages: Pages, length: usize }

impl Bytes {
    /// Room for so many; None: there is no memory for them.
    pub fn new(length: usize) -> Option<Self> {
        let mut bytes = Self { pages: Pages::new(length.checked_add(8)?.checked_next_multiple_of(PAGE)?)?, length };
        bytes.mark()?;
        Some(bytes)
    }
    /// Room for so many, that of `old` where it is enough: what was there may still be.
    pub fn instead(old: Option<Self>, length: usize) -> Option<Self> {
        match old {
            Some(mut old) if length.checked_add(8).is_some_and(|all| all <= old.pages.len()) => { old.length = length; old.mark()?; Some(old) }
            old => { drop(old); Self::new(length) }
        }
    }
    // The worker gets whole pages: how many of the bytes count stands at their end.
    fn mark(&mut self) -> Option<()> { *self.pages.as_mut_slice().last_chunk_mut()? = (self.length as u64).to_le_bytes(); Some(()) }
    pub fn as_slice(&self) -> &[u8] { &self.pages.as_slice()[..self.length] }
    pub fn as_mut_slice(&mut self) -> &mut [u8] { &mut self.pages.as_mut_slice()[..self.length] }
}

/// A question, in the worker.
pub struct Asked<'a> { pub question: u64, pub bytes: &'a [u8], piece: &'a mut Option<Mapping>, answered: bool }

impl Asked<'_> {
    /// Answers with so many bytes, which `put` writes; what is not answered ends the worker.
    pub fn answer(&mut self, length: usize, put: impl FnOnce(&mut [u8])) {
        let answered = || {
            if !Endpoint(BACK).call(&Message::new(length, SPACE), ROOM).ok()?.cap_received { return None; }
            let mut room = Mapping::new(ROOM).ok()?;
            put(room.as_mut_slice().get_mut(..length)?);
            drop(room);
            ipc::drop_cap(ROOM).ok()
        };
        self.answered = answered().is_some();
    }

    /// Reads the file the program asks about from a place on; the bytes read, fewer at its end or if it cannot be read.
    pub fn read(&mut self, at: usize, buffer: &mut [u8]) -> usize {
        let mut read = 0;
        for part in buffer.chunks_mut(MOST) {
            let Some(got) = self.piece(at + read, part) else { break };
            read += got;
            if got < part.len() { break; }
        }
        read
    }
    fn piece(&mut self, at: usize, buffer: &mut [u8]) -> Option<usize> {
        let received = Endpoint(BACK).call(&Message::new(at, READ | buffer.len() << LONG), PIECE).ok()?;
        // Lent once, it is written anew each time.
        if received.cap_received { *self.piece = Some(Mapping::new(PIECE).ok()?); }
        let got = received.data[0].min(buffer.len());
        buffer[..got].copy_from_slice(self.piece.as_ref()?.as_slice().get(..got)?);
        Some(got)
    }
}

/// At the start of `main`: a worker answers with `read` here for as long as it lives; in the program itself nothing
/// happens.
pub fn serve(read: impl FnMut(&mut Asked)) {
    let Some((_, question)) = process::worker() else { return };
    let _ = answers(question, read);
    process::exit()
}
fn answers(mut question: u64, mut read: impl FnMut(&mut Asked)) -> Option<()> {
    let mut piece = None;
    loop {
        let input = Mapping::new(INPUT).ok()?;
        let (bytes, length) = input.as_slice().split_last_chunk::<8>()?;
        let mut asked = Asked { question, bytes: bytes.get(..u64::from_le_bytes(*length) as usize)?, piece: &mut piece, answered: false };
        read(&mut asked);
        if !asked.answered { return None; }
        drop(input);
        ipc::drop_cap(INPUT).ok()?;
        let next = Endpoint(BACK).call(&Message::new(0, NEXT), INPUT).ok()?;
        if !next.cap_received { return None; }
        question = next.data[0] as u64;
    }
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

fn none(error: Error) -> Lost { if matches!(error, Error::NoMemory) { Lost::Memory } else { Lost::None(error) } }

/// A worker that reads; dropped, it is stopped.
pub struct Reader {
    pid: u64, back: Endpoint,
    /// The room lent for the answer, by the handle it is taken back with, and what the next answer may have instead.
    room: Option<(Bytes, usize)>, spare: Option<Bytes>,
    /// The piece of a file handed over last; the right to say the next question.
    piece: Option<Pages>, turn: Option<usize>,
    /** There was no memory for its answer. */ short: bool, ended: bool,
}

impl Reader {
    /// Starts one that is asked `question` about the bytes, which it can read only.
    pub fn start(bytes: &Bytes, question: u64) -> Result<Self, Lost> {
        let whole = bytes.pages.share().map_err(none)?;
        let lent = ipc::mint(whole, CAP_READ, 0, 0);
        let _ = ipc::drop_cap(whole);
        let lent = lent.map_err(none)?;
        let started = Endpoint::create().and_then(|back| {
            let started = process::start_worker(question, 0, &[process::grant(INPUT, lent, CAP_READ), process::grant(BACK, back.0, CAP_WRITE)]);
            if started.is_err() { let _ = ipc::drop_cap(back.0); }
            Ok(Self { pid: started?, back, room: None, spare: None, piece: None, turn: None, short: false, ended: false })
        });
        let _ = ipc::drop_cap(lent);
        let reader = started.map_err(none)?;
        // Without its notice nothing would say that it ended.
        process::watch(reader.pid, reader.back).map_err(none)?;
        Ok(reader)
    }

    pub fn pid(&self) -> u64 { self.pid }

    /// Asks the next question, once the one before is answered. `spare` is an answer no longer needed, whose room the next
    /// one may have.
    pub fn ask(&mut self, bytes: &Bytes, question: u64, spare: Option<Bytes>) -> Result<(), Lost> {
        let turn = self.turn.take().ok_or(Lost::None(Error::Invalid))?;
        if spare.is_some() { self.spare = spare; }
        let shared = bytes.pages.share();
        let asked = match shared { Ok(whole) => ipc::reply_saved(turn, &Message::new(question as usize, 0).with_cap(whole, CAP_READ)), Err(error) => { let _ = ipc::drop_cap(turn); Err(error) } };
        if let Ok(whole) = shared { let _ = ipc::drop_cap(whole); }
        asked.map_err(none)
    }

    /// Waits for its answer, `ms` milliseconds at most (0: until something comes of it); None: it still reads.
    pub fn wait(&mut self, ms: u32) -> Option<Result<Bytes, Lost>> { self.wait_with(ms, &mut |_, _| 0) }

    /// The same of one that asks for pieces of a file: `file` reads from a place on, and returns how many bytes it read.
    pub fn wait_with(&mut self, ms: u32, file: &mut dyn FnMut(usize, &mut [u8]) -> usize) -> Option<Result<Bytes, Lost>> {
        let until = (ms > 0).then(|| crate::time::uptime_ms() + ms as usize);
        loop {
            let left = until.map_or(0, |until| until.saturating_sub(crate::time::uptime_ms()).max(1) as u32);
            let received = match self.back.recv_timeout(0, left) {
                Ok(received) => received,
                Err(Error::Other(ERR_TIMEOUT)) => return None,
                Err(error) => return Some(Err(Lost::None(error))),
            };
            if let Some(exit) = received.exit {
                self.ended = true;
                return Some(Err(match Exit::from_reason(exit.reason) { Exit::Memory => Lost::Memory, _ if self.short => Lost::Memory, exit => Lost::Broken(exit) }));
            }
            if !received.is_call { continue; }
            match received.data[1] & ((1 << LONG) - 1) {
                SPACE => self.lend(received.data[0]),
                READ => self.hand(received.data[0], (received.data[1] >> LONG).min(MOST), file),
                _ => {
                    self.turn = ipc::save_reply().ok();
                    // It asks for more without an answer to the last: it is not what it was.
                    return Some(self.take_back().ok_or(Lost::Broken(Exit::Code(0))));
                }
            }
            if until.is_some_and(|until| crate::time::uptime_ms() >= until) { return None; }
        }
    }

    // It gets room for an answer once; one that asks again gets nothing, and has no answer then.
    fn lend(&mut self, length: usize) {
        let asked = self.take_back().is_none();
        if asked {
            self.room = Bytes::instead(self.spare.take(), length).and_then(|bytes| { let whole = bytes.pages.share().ok()?; Some((bytes, whole)) });
            self.short |= self.room.is_none();
        }
        let _ = ipc::reply(&self.room.as_ref().map_or(Message::new(0, 0), |room| Message::new(0, 0).with_cap(room.1, CAP_READ | CAP_WRITE)));
    }

    // The room of the answer, which the worker can write into no longer.
    fn take_back(&mut self) -> Option<Bytes> {
        let (bytes, whole) = self.room.take()?;
        let taken = ipc::revoke(whole);
        let _ = ipc::drop_cap(whole);
        taken.is_ok().then_some(bytes)
    }

    fn hand(&mut self, at: usize, length: usize, file: &mut dyn FnMut(usize, &mut [u8]) -> usize) {
        let first = self.piece.is_none();
        if first { self.piece = Pages::new(MOST); }
        let got = self.piece.as_mut().map_or(0, |piece| file(at, &mut piece.as_mut_slice()[..length]).min(length));
        let lent = self.piece.as_ref().filter(|_| first).and_then(|piece| piece.share().ok());
        let _ = ipc::reply(&lent.map_or(Message::new(got, 0), |lent| Message::new(got, 0).with_cap(lent, CAP_READ)));
        if let Some(lent) = lent { let _ = ipc::drop_cap(lent); }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        if !self.ended && crate::control::kill(self.pid).is_ok() { while self.back.recv_timeout(0, GONE_MS).is_ok_and(|received| received.exit.is_none()) {} }
        if let Some(turn) = self.turn.take() { let _ = ipc::drop_cap(turn); }
        let _ = self.take_back();
        let _ = ipc::drop_cap(self.back.0);
    }
}
