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

// Same monotonic minute boundaries as netstack, sampled at the radio end of wlanfm.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Sends {
    pub posted: u64,
    pub ok: u64,
    pub discarded: u64,
    pub postponed: u64,
    pub no_ack: u64,
    pub busy: u64,
    pub failed: u64,
    pub reply_lost: u64,
}

#[derive(Default)]
pub struct Minutes {
    minute: u64,
    pub sends: Sends,
}

impl Minutes {
    pub fn roll(&mut self, now_ms: u64) -> Option<(u64, Sends)> {
        let minute = now_ms / 60_000;
        if minute == self.minute { return None; }
        let sample = self.take();
        self.minute = minute;
        sample
    }

    pub fn take(&mut self) -> Option<(u64, Sends)> {
        let old = self.minute;
        let counts = core::mem::take(&mut self.sends);
        (counts != Sends::default()).then_some((old, counts))
    }
}

// A paired station has at most one unanswered HTT data descriptor.
#[derive(Default)]
pub struct Timing {
    link_us: u64,
    first: u8,
    posted_us: Option<u64>,
    busy_ms: Option<u64>,
    pub sample: Sample,
}

#[derive(Default, PartialEq, Eq, Debug)]
pub struct Sample {
    pub repeated: u64,
    pub completed: u64,
    pub sum_us: u64,
    pub max_us: u64,
    // Twenty millisecond bins with an overflow bin from 500 ms, split by ACK.
    pub ack: [u32; 26],
    pub other: [u32; 26],
}

impl Timing {
    pub fn joined(&mut self, us: u64) {
        self.link_us = us;
        self.first = 0;
        self.posted_us = None;
        self.busy_ms = None;
    }

    pub fn busy(&mut self, us: u64) {
        let ms = us / 1_000;
        if self.busy_ms.replace(ms) == Some(ms) { self.sample.repeated += 1; }
    }

    pub fn posted(&mut self, us: u64) {
        self.posted_us = Some(us);
        self.busy_ms = None;
    }

    pub fn completed(&mut self, us: u64, ack: bool) -> Option<(u8, u64, u64)> {
        let elapsed = us.saturating_sub(self.posted_us.take()?);
        let bins = if ack { &mut self.sample.ack } else { &mut self.sample.other };
        bins[(elapsed / 20_000).min(25) as usize] += 1;
        self.sample.completed += 1;
        self.sample.sum_us += elapsed;
        self.sample.max_us = self.sample.max_us.max(elapsed);
        if self.first == 20 { return None; }
        self.first += 1;
        Some((self.first, us.saturating_sub(self.link_us) / 1_000, elapsed))
    }
}
