//! A trial reads the previous slot's journal until init explicitly confirms this boot (801-EFF-0038).
use alloc::{boxed::Box, vec::Vec};
use crate::{journal, session::{self, Session}, update::Trial};

pub const MAX_BYTES: usize = 8 * session::RECORDS_MAX * journal::LINE_MAX;
pub const CHECK_MS: u64 = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name { Journal, New }
impl Name {
    pub fn as_str(self) -> &'static str { match self { Self::Journal => "journal", Self::New => "journal.new" } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    ReadOld, OpenNew, WriteNew, WriteEmpty, ShortWrite, FlushNew, ReadNew, CheckNew,
    RemoveOld, Promote, ReadFinal, CheckFinal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Io, Bounds, Journal(session::Error), Held, Replace(Step, mind::fs::Error) }

// Reuse never creates or truncates. Only the first recovery may report WriteEmpty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteMode { Ordinary, Recover, Reuse }

/// Missing is only NotFound; write_new must write the whole bounded file and flush before returning success.
pub trait Files {
    fn read(&mut self, name: Name, max: usize) -> Result<Option<Vec<u8>>, Error>;
    fn write_new(&mut self, bytes: &[u8], mode: WriteMode) -> Result<(), Error>;
    fn remove_journal(&mut self) -> Result<(), Error>;
    fn promote(&mut self) -> Result<(), Error>;
}

// Expose the phase and an enum only. An absent history is never an empty one.
fn required(files: &mut impl Files, name: Name, step: Step) -> Result<Vec<u8>, Error> {
    match files.read(name, MAX_BYTES) {
        Ok(Some(bytes)) => Ok(bytes),
        Ok(None) => Err(Error::Replace(step, mind::fs::Error::NotFound)),
        Err(Error::Io) => Err(Error::Replace(step, mind::fs::Error::Io)),
        Err(e) => Err(e),
    }
}

/// A failed notice is retried on the next heartbeat, not cached as if init received it.
pub fn notice<T: Copy + Eq>(last: &mut Option<T>, step: T, send: impl FnOnce() -> bool) -> bool {
    if *last == Some(step) { return true; }
    if !send() { return false; }
    *last = Some(step);
    true
}

// The journal decoder and session constructor each use large bounded arrays; their stack frames must not overlap.
#[inline(never)]
fn decode(bytes: &[u8], agent: &str) -> Result<(Vec<session::Record>, Vec<bool>), Error> {
    let result = journal::read(bytes, agent);
    match &result {
        Ok((records, count, done)) => Ok((records[..*count].iter().flatten().copied().collect(), done[..*count].to_vec())),
        Err(e) => Err(Error::Journal(*e)),
    }
}

#[inline(never)]
fn restored(agent: &str, records: &[session::Record], done: &[bool], now: u64) -> Result<Box<Session>, Error> {
    Session::restore(agent, records, done, now).map(Box::new).map_err(Error::Journal)
}

pub struct Gate { held: bool, source: Option<Name>, check_at: u64, failure: Option<Error> }
impl Gate {
    pub fn new(trial: bool) -> Self { Self { held: trial, source: None, check_at: 0, failure: None } }
    pub fn held(&self) -> bool { self.held }
    pub fn writable(&self) -> bool { !self.held && self.failure.is_none() }
    pub fn failure(&self) -> Option<Error> { self.failure }

    /// Trial recovery has no write side effects; an unreadable primary never falls through to a different history.
    #[inline(never)]
    pub fn restore(&mut self, files: &mut impl Files, agent: &str, now: u64) -> Result<Box<Session>, Error> {
        let bytes = match files.read(Name::Journal, MAX_BYTES)? {
            Some(bytes) => { self.source = Some(Name::Journal); bytes }
            None => match files.read(Name::New, MAX_BYTES)? {
                Some(bytes) => { self.source = Some(Name::New); bytes }
                None => Vec::new(),
            },
        };
        if bytes.len() > MAX_BYTES { return Err(Error::Bounds); }
        let (records, done) = decode(&bytes, agent)?;
        let mut session = restored(agent, &records, &done, now)?;
        session.hold_journal(self.held);
        if !self.held {
            if let Err(e) = self.maintain(files, &session) { self.failure = Some(e); session.fail_journal(); }
        }
        Ok(session)
    }

    pub fn check_due(&mut self, now: u64) -> bool {
        if !self.held || now < self.check_at { return false; }
        self.check_at = now.saturating_add(CHECK_MS);
        true
    }

    /// A missing/refused/deciding answer never opens the gate, even after a locally accepted heartbeat.
    pub fn observe(&mut self, trial: Option<Trial>, files: &mut impl Files, session: &mut Session) -> Result<bool, Error> {
        if !self.held || trial != Some(Trial::Confirmed) { return Ok(false); }
        if let Err(e) = self.maintain(files, session) { self.failure = Some(e); return Err(e); }
        self.failure = None;
        self.held = false;
        session.hold_journal(false);
        Ok(true)
    }

    pub fn rewrite(&mut self, files: &mut impl Files, session: &Session) -> Result<(), Error> {
        if self.held { return Err(Error::Held); }
        if let Some(e) = self.failure { return Err(e); }
        let result = self.compact(files, session);
        if let Err(e) = result { self.failure = Some(e); }
        result
    }

    fn maintain(&mut self, files: &mut impl Files, session: &Session) -> Result<(), Error> {
        if self.source == Some(Name::New) {
            files.promote()?;
            self.source = Some(Name::Journal);
        }
        if self.source.is_some() { self.compact(files, session)?; }
        Ok(())
    }

    // The VFS gives a slow drive ten seconds of quiet. The caller checks its PID again on each attempt.
    #[inline(never)]
    pub fn recover_open(&mut self, files: &mut impl Files, session: &mut Session, initial_pid: u64, pid: u64) -> Result<bool, Error> {
        use mind::fs::Error::{Io, NotFound};
        if self.held || initial_pid == 0 || initial_pid != pid { return Ok(false); }
        // An absent parent can return NotFound even with MODE_CREATE. Never create a missing history.
        let Some(slot) = session.replacement_slot() else { return Ok(false); };
        let mode = match self.failure {
            Some(Error::Replace(Step::OpenNew, Io | NotFound)) => WriteMode::Recover,
            Some(Error::Replace(Step::WriteEmpty, Io)) if self.source == Some(Name::Journal) => {
                // Spend the one extra attempt even if the history can no longer be read.
                self.failure = Some(Error::Replace(Step::WriteNew, Io));
                WriteMode::Reuse
            }
            _ => return Ok(false),
        };
        let old = required(files, Name::Journal, Step::ReadOld)?;
        if old.len() > MAX_BYTES || !old.ends_with(b"\n") { return Err(Error::Bounds); }
        let (records, done) = decode(&old, session.agent_id())?;
        if !session.previous_journal().eq(records.into_iter().zip(done)) { return Err(Error::Journal(session::Error::Conflict)); }
        drop(old);
        let bytes = Self::encode(session)?;
        if let Err(e) = self.replace(files, &bytes, mode) {
            self.failure = Some(e);
            return Err(e);
        }
        session.recovered(slot).map_err(Error::Journal)?;
        self.failure = None;
        Ok(true)
    }

    fn encode(session: &Session) -> Result<Vec<u8>, Error> {
        let mut bytes = Vec::new();
        if !journal::write_all(session.journal(), &mut |b| {
            if b.len() > MAX_BYTES.saturating_sub(bytes.len()) { return false; }
            bytes.extend_from_slice(b); true
        }) { return Err(Error::Bounds); }
        Ok(bytes)
    }

    fn compact(&mut self, files: &mut impl Files, session: &Session) -> Result<(), Error> {
        self.replace(files, &Self::encode(session)?, WriteMode::Ordinary)
    }

    fn replace(&mut self, files: &mut impl Files, bytes: &[u8], mode: WriteMode) -> Result<(), Error> {
        let verify = mode != WriteMode::Ordinary;
        files.write_new(bytes, mode)?;
        if verify && required(files, Name::New, Step::ReadNew)? != bytes {
            return Err(Error::Replace(Step::CheckNew, mind::fs::Error::Conflict));
        }
        files.remove_journal()?;
        self.source = Some(Name::New);
        files.promote()?;
        if verify && required(files, Name::Journal, Step::ReadFinal)? != bytes {
            return Err(Error::Replace(Step::CheckFinal, mind::fs::Error::Conflict));
        }
        self.source = Some(Name::Journal);
        Ok(())
    }
}
