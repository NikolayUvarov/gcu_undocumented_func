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

// Times are host observations of completed descriptors, not time on air.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Run {
    pub start_us: u64,
    pub end_us: u64,
    pub pending_us: u64,
    pub missing: u64,
    // First four failed posts of this run, in uptime order.
    pub posts_us: [u64; 4],
}

#[derive(Default, PartialEq, Eq, Debug)]
pub struct Recoveries {
    pub count: u64,
    pub longest: Run,
}

impl Run {
    fn observe(&mut self, posted: u64, done: u64, ack: Option<bool>, stats: &mut Recoveries) {
        let Some(ack) = ack else { *self = Self::default(); return };
        if self.missing == 0 {
            if ack { return; }
            self.start_us = posted;
        }
        self.end_us = done;
        self.pending_us = self.pending_us.saturating_add(done.saturating_sub(posted));
        if !ack {
            if let Some(next) = self.posts_us.get_mut(self.missing as usize) { *next = posted; }
            self.missing = self.missing.saturating_add(1);
            return;
        }
        let run = core::mem::take(self);
        stats.count += 1;
        if stats.count == 1 || run.end_us.saturating_sub(run.start_us) > stats.longest.end_us.saturating_sub(stats.longest.start_us) {
            stats.longest = run;
        }
    }
}

// A paired station has at most one unanswered HTT data descriptor.
#[derive(Default)]
pub struct Timing {
    link_us: u64,
    first: u8,
    pending: Option<(u64, usize)>,
    loss: Option<(u64, u64)>,
    busy_ms: Option<u64>,
    pub sample: Sample,
    pub open: Run,
}

#[derive(Default, PartialEq, Eq, Debug)]
pub struct Sample {
    pub repeated: u64,
    pub completed: u64,
    pub sum_us: u64,
    pub max_us: u64,
    pub recoveries: Recoveries,
    // Ethernet length at wlanfm, including its header. Discard and postpone have no ACK outcome.
    pub size_ack: [u32; 4],
    pub size_no_ack: [u32; 4],
    // Next outcome after a no-ACK by post spacing, counted in the later completion's minute.
    pub next_ack: [u32; 4],
    pub next_no_ack: [u32; 4],
    // Service-observed no-ACK completion to next accepted post. No frame contents retained.
    pub gap_ack: [u32; 4],
    pub gap_no_ack: [u32; 4],
    // Twenty millisecond bins with an overflow bin from 500 ms, split by ACK.
    pub ack: [u32; 26],
    pub other: [u32; 26],
}

fn spacing(us: u64) -> usize {
    match us {
        0..=49_999 => 0, 50_000..=499_999 => 1, 500_000..=1_500_000 => 2, _ => 3,
    }
}

impl Timing {
    pub fn joined(&mut self, us: u64) {
        self.open = Run::default();
        self.link_us = us;
        self.first = 0;
        self.pending = None;
        self.loss = None;
        self.busy_ms = None;
    }

    pub fn busy(&mut self, us: u64) {
        let ms = us / 1_000;
        if self.busy_ms.replace(ms) == Some(ms) { self.sample.repeated += 1; }
    }

    pub fn posted(&mut self, us: u64, len: usize) {
        let bucket = match len { 0..=128 => 0, 129..=512 => 1, 513..=1200 => 2, _ => 3 };
        self.pending = Some((us, bucket));
        self.busy_ms = None;
    }

    pub fn completed(&mut self, us: u64, ack: Option<bool>) -> Option<(u8, u64, u64)> {
        let (posted, bucket) = self.pending.take()?;
        match ack {
            Some(true) => self.sample.size_ack[bucket] += 1,
            Some(false) => self.sample.size_no_ack[bucket] += 1,
            None => {}
        }
        if let (Some((first, done)), Some(success)) = (self.loss.take(), ack) {
            if let Some(elapsed) = posted.checked_sub(first) {
                let counts = if success { &mut self.sample.next_ack } else { &mut self.sample.next_no_ack };
                counts[spacing(elapsed)] += 1;
            }
            if let Some(elapsed) = posted.checked_sub(done) {
                let counts = if success { &mut self.sample.gap_ack } else { &mut self.sample.gap_no_ack };
                counts[spacing(elapsed)] += 1;
            }
        }
        if ack == Some(false) && posted <= us { self.loss = Some((posted, us)); }
        self.open.observe(posted, us, ack, &mut self.sample.recoveries);
        let elapsed = us.saturating_sub(posted);
        let bins = if ack == Some(true) { &mut self.sample.ack } else { &mut self.sample.other };
        bins[(elapsed / 20_000).min(25) as usize] += 1;
        self.sample.completed += 1;
        self.sample.sum_us += elapsed;
        self.sample.max_us = self.sample.max_us.max(elapsed);
        if self.first == 20 { return None; }
        self.first += 1;
        Some((self.first, us.saturating_sub(self.link_us) / 1_000, elapsed))
    }
}
