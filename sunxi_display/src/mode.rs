//! The mode the driver sets (100004-DRV-0122). TCON TV 0 has no divider of its own: its pixel clock is the one init's
//! CCU writes make (`clock=`), so only a timing at that clock can be set. The PHY has settings up to 148.5 MHz.
//! With `screen=WxH` the region is a screen of that size (the first screen), and the mode must be that size.
use crate::edid::Edid;
use crate::timing::{self, Timing};

/// The highest pixel clock the PHY's settings here cover.
pub const PHY_MAX_KHZ: u32 = 148_500;
/// How far a timing's clock may be from the clock init made: 0.5 %, so 59.94 Hz timings run at 60 Hz.
pub const CLOCK_SLACK_PER_MILLE: u32 = 5;

/// Why the mode was chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// CTA-861's 1920x1080 at 60 Hz, which the monitor lists (a VIC or a detailed timing).
    Cea1080p60,
    /// The monitor's preferred timing.
    Preferred,
    /// The largest other timing the monitor lists at the clock.
    Listed,
    /// No EDID could be read: CTA-861's 1920x1080 at 60 Hz, which an HDMI sink takes.
    Assumed,
}

/// What can be set: the pixel clock init made, and the screen's size if the region is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits { pub clock_khz: u32, pub screen: Option<(u16, u16)>, pub region_bytes: usize }

impl Limits {
    pub fn allows(&self, t: &Timing) -> bool {
        let near = (t.pixel_khz as u64).abs_diff(self.clock_khz as u64) * 1000 <= self.clock_khz as u64 * CLOCK_SLACK_PER_MILLE as u64;
        let fits = match self.screen {
            Some((w, h)) => t.h_active == w && t.v_active == h,
            None => t.h_active as usize * 4 * t.v_active as usize <= self.region_bytes,
        };
        near && fits && self.clock_khz <= PHY_MAX_KHZ && !t.interlaced && t.check().is_ok()
    }
}

/// The mode for a monitor with `edid` (None when it could not be read), or None when it lists nothing `limits` allow.
pub fn choose(edid: Option<&Edid>, limits: &Limits) -> Option<(Timing, Why)> {
    let cea = timing::CEA_1080P60;
    let Some(edid) = edid else { return limits.allows(&cea).then_some((cea, Why::Assumed)) };
    let vics = || edid.vics[..edid.vic_count].iter().filter_map(|&v| timing::cta(v));
    let listed = |t: &Timing| edid.timings().any(|d| d == *t) || vics().any(|v| v == *t);
    if limits.allows(&cea) && listed(&cea) { return Some((cea, Why::Cea1080p60)); }
    if let Some(p) = edid.preferred().filter(|p| limits.allows(p)) { return Some((p, Why::Preferred)); }
    edid.timings().chain(vics()).filter(|t| limits.allows(t))
        .max_by_key(|t| (t.h_active as u32 * t.v_active as u32, t.refresh_millihertz()))
        .map(|t| (t, Why::Listed))
}
