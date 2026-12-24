//! Per-session observations for the wlanfm client. A caller may expire before the reply.
#[cfg(not(test))]
use mind::idl::wlanfm::{Event, Happened};
#[cfg(test)]
use crate::wlanfm::{Event, Happened};

pub fn deliver<E>(pending: &mut Option<Event>, reply: impl FnOnce(Option<&Event>) -> Result<(), E>) -> Result<(), E> {
    reply(pending.as_ref())?;
    *pending = None;
    Ok(())
}

// The peer is gone. Neither the service nor the radio can still announce it as joined.
pub fn idle(pending: Option<Event>, mut next: impl FnMut() -> Option<Event>) -> Option<Event> {
    let mut event = pending;
    loop {
        let e = event.take().or_else(&mut next)?;
        if e.happened != Happened::LinkUp { return Some(e); }
    }
}

// Report the first successful data completion after at least four consecutive NO ACKs, once per association.
#[derive(Default)]
pub struct DataGap {
    first_ms: usize,
    missing: u64,
    reported: bool,
}

impl DataGap {
    pub fn completed(&mut self, success: bool, now: impl FnOnce() -> usize) -> Option<(u64, usize)> {
        if self.reported { return None; }
        if !success {
            if self.missing == 0 { self.first_ms = now(); }
            self.missing = self.missing.saturating_add(1);
            return None;
        }
        let missing = core::mem::take(&mut self.missing);
        if missing < 4 { return None; }
        self.reported = true;
        Some((missing, now().wrapping_sub(self.first_ms)))
    }
}
