// Fixed SH366101 word reads for the frost gauge owner (100005-KRN-0408).
use super::dw_i2c::I2cBus;

const ADDRESS: u8 = 0x55;
pub(super) const POLL_MS: u64 = 5_000;
const STALE_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reading {
    pub percent: u8,
    pub millivolts: u16,
    pub sampled_ms: u64,
}

impl Reading {
    pub fn fresh(self, now_ms: u64) -> Option<Self> {
        (self.percent <= 100 && (2000..=5000).contains(&self.millivolts) && now_ms.checked_sub(self.sampled_ms)? < STALE_MS).then_some(self)
    }
}

#[derive(Default)]
pub struct Gauge {
    last_attempt: Option<u64>,
    cached: Option<Reading>,
}

impl Gauge {
    // The service must call this on losing the clock or the controller.
    pub fn invalidate(&mut self) {
        self.cached = None;
    }

    // Use monotonic uptime for both polling and expiry, including failed requests.
    pub fn poll(&mut self, bus: &mut impl I2cBus, now_ms: u64) -> Option<Reading> {
        if let Some(last) = self.last_attempt {
            let Some(elapsed) = now_ms.checked_sub(last) else {
                self.invalidate();
                return None;
            };
            if elapsed < POLL_MS {
                return self.cached.and_then(|value| value.fresh(now_ms));
            }
        }
        self.last_attempt = Some(now_ms);
        self.invalidate();
        let mut bytes = [0; 2];
        bus.transfer(ADDRESS, &[0x04], &mut bytes).ok()?;
        let millivolts = u16::from_le_bytes(bytes);
        if !(2000..=5000).contains(&millivolts) {
            return None;
        }
        bus.transfer(ADDRESS, &[0x1c], &mut bytes).ok()?;
        let level = u16::from_le_bytes(bytes);
        if level > 100 {
            return None;
        }
        self.cached = Some(Reading {
            percent: level as u8,
            millivolts,
            sampled_ms: now_ms,
        });
        self.cached
    }
}
