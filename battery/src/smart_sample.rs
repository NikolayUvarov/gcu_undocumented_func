// The independent power signal and the raw percentage are available only before status conversion.
use super::{api, sbs};

pub const PERIOD_MS: u64 = 5_000;

pub fn sample(present: bool, last: Result<sbs::Reading, sbs::SmbusError>, read_at: u64, now: u64)
    -> Result<api::SampleData, api::Error> {
    if !present { return Err(api::Error::NoBattery); }
    let r = last.map_err(|_| api::Error::Unavailable)?;
    if r.percent > 100 || now.checked_sub(read_at).is_none_or(|age| age >= 2 * PERIOD_MS) {
        return Err(api::Error::Unavailable);
    }
    let s = r.state();
    let supply = if !s.ac_from_charger && r.ac.is_none() { api::Supply::Unknown }
        else if s.on_ac { api::Supply::External } else { api::Supply::Battery };
    Ok(api::SampleData {
        sampled_ms: read_at, percent: s.percent, millivolts: s.millivolts, supply,
        filling: if s.charging { api::Filling::Yes } else { api::Filling::No },
    })
}
