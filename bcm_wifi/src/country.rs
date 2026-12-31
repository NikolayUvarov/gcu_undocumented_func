// A country's limits (wlanhw.wit 1.3, 550-NET-0035): the channels the station may use and those it may only listen on,
// as bit masks, and the most EIRP on each. None until first set, when 1.1's ways hold, as the station of stage A sets
// none (so does wlansim).
pub const CHANNELS: core::ops::RangeInclusive<u8> = 1..=13;
const PROBE_REQUEST: u8 = 0x40;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Country { channels: u16, listen: u16, eirp: [u8; 14], world: bool }

// What a country asks of the transmit power on one channel: the most EIRP in dBm, and whether it is the world's rule, `00`,
// under which a radio sends at no more than 75 % of its power (801-DRV-0071).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Limit { pub eirp: Option<u8>, pub world: bool }

impl Country {
    pub fn allows(c: Option<Country>, channel: u8) -> bool { c.map_or(CHANNELS.contains(&channel), |c| c.channels >> channel & 1 != 0) }

    pub fn limit(c: Option<Country>, channel: u8) -> Limit {
        c.map_or(Limit::default(), |c| Limit { eirp: c.eirp.get(channel as usize).copied(), world: c.world })
    }

    // Whether `frame` may go out on `channel`: no probe request where the station may only listen.
    pub fn may_send(c: Option<Country>, channel: u8, frame: &[u8]) -> bool {
        let Some(c) = c else { return true };
        c.channels >> channel & 1 != 0 && !(c.listen >> channel & 1 != 0 && frame.first() == Some(&PROBE_REQUEST))
    }

    // The limits checked: two capital letters or the world's `00` (1.3), each channel once and the radio's own.
    pub fn from(code: &str, limits: impl IntoIterator<Item = (u8, u8, bool)>) -> Option<Country> {
        if code != "00" && (code.len() != 2 || !code.bytes().all(|b| b.is_ascii_uppercase())) { return None; }
        let mut c = Country { channels: 0, listen: 0, eirp: [0; 14], world: code == "00" };
        for (channel, eirp, listen) in limits {
            if !CHANNELS.contains(&channel) || c.channels >> channel & 1 != 0 { return None; }
            c.channels |= 1 << channel;
            c.eirp[channel as usize] = eirp;
            if listen { c.listen |= 1 << channel; }
        }
        Some(c)
    }
}
