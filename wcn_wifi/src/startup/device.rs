//! A successful passive survey hands its HTC session and CE indices to one station service.
pub use wcn_wifi::device::{Device, Queue};
use super::{CeBus, Error, Pool, Startup, State, Tune, WcnRadio};

impl Startup {
    pub fn station_parts<'a, I: CeBus, D: Pool>(&'a mut self, io: &'a mut I, dma: &'a mut D, now: fn() -> usize)
        -> Result<(&'a mut WcnRadio, Device<'a, I, D>), Error>
    {
        let run = self.survey.as_ref().ok_or(Error::Busy)?;
        if self.state != State::SurveyDone || self.pending.is_some() || run.tune != Tune::Off || run.sent != 3
            || self.pool_base != dma.base() || !self.radio.ready || self.radio.scanning || !self.radio.full_reorder
            || self.radio.htt_version != (3, 109) || !self.radio.station_services.peer_confirmation
            || !self.radio.station_services.management_wmi { return Err(Error::Busy); }
        Self::empty_inbox(io, 1)?;
        let device = Device::take(io, dma, &mut self.htc, &mut self.queue, now, self.rx, run.round + 4)
            .map_err(|_| Error::Protocol)?;
        // Invalidate the startup state machine so a dropped station cannot restart an old pipe.
        self.state = State::Idle;
        Ok((&mut self.radio, device))
    }
}
