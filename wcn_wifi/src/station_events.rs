//! One outstanding event for the wlanfm client. A caller may expire before the reply.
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
