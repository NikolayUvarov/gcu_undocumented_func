//! The order the driver follows (100004-DRV-0122), on any `Soc`: the controller found and its DDC master and PHY glue
//! set; a monitor's EDID read; then a mode lit from the scan-out back to the HDMI (the DE's mixer and plane, TCON TOP's
//! routes, TCON TV 0's timing and start, then the HDMI's composer, PHY with its lock, and video path), which is DRM's
//! order on Linux: the CRTC before the encoder, the plane's buffer ready before the TCON reads it.
use crate::edid::{self, Edid};
use crate::hdmi::{self, Fault, Identity};
use crate::soc::Soc;
use crate::timing::Timing;
use crate::{de33, tcon};

/// The EDID's bytes the driver reads: the base block and the first extension.
pub const EDID_BYTES: usize = 2 * edid::BLOCK;
/// Reads of a block before its fault is kept.
pub const EDID_TRIES: u32 = 3;

/// The framebuffer the plane scans: its physical address (below 4 GiB) and pitch in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scanout { pub address: u32, pub pitch: u32 }

/// The controller found: its identity, then the PHY glue, TCON TV 0's HDMI pad and the DDC master set.
pub fn start<S: Soc>(soc: &mut S) -> Result<Identity, Fault> {
    let id = hdmi::identity(soc)?;
    hdmi::glue(soc);
    tcon::init(soc);
    hdmi::init(soc);
    Ok(id)
}

/// The EDID into `out`: the base block, and the first extension when the base block announces one and it reads. The
/// bytes read, or the base block's last fault after EDID_TRIES reads. The blocks' checksums are the parser's to check.
pub fn read_edid<S: Soc>(soc: &mut S, out: &mut [u8; EDID_BYTES]) -> Result<usize, Fault> {
    fn read<S: Soc>(soc: &mut S, offset: u8, into: &mut [u8]) -> Result<(), Fault> {
        let mut last = Ok(());
        for _ in 0..EDID_TRIES {
            last = hdmi::ddc_read(soc, offset, into);
            if last.is_ok() { break; }
        }
        last
    }
    out.fill(0);
    read(soc, 0, &mut out[..edid::BLOCK])?;
    if out[126] == 0 { return Ok(edid::BLOCK); }
    if read(soc, edid::BLOCK as u8, &mut out[edid::BLOCK..]).is_err() { out[edid::BLOCK..].fill(0); return Ok(edid::BLOCK); }
    Ok(EDID_BYTES)
}

/// The EDID parsed, or why it could not be.
pub fn parse(bytes: &[u8]) -> Result<Edid, edid::Error> { Edid::parse(bytes) }

/// What lighting did: how long the PHY's PLL took to lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lit { pub lock_us: u64 }

/// `t` lit at the pixel clock `clock_khz` init's CCU writes made, scanning `scanout`. On a fault the TCON and the PHY
/// are left off.
pub fn light<S: Soc>(soc: &mut S, t: &Timing, clock_khz: u32, scanout: Scanout) -> Result<Lit, Fault> {
    hdmi::phy_setting(clock_khz).ok_or(Fault::PhyClock(clock_khz))?;
    de33::open(soc);
    de33::mixer(soc, t.h_active, t.v_active);
    de33::layer(soc, t.h_active, t.v_active, scanout.pitch, scanout.address);
    tcon::route(soc);
    tcon::set(soc, t);
    tcon::enable(soc);
    hdmi::composer(soc, t);
    match hdmi::phy(soc, clock_khz) {
        Ok(lock_us) => { hdmi::video(soc); Ok(Lit { lock_us }) }
        Err(fault) => { tcon::disable(soc); Err(fault) }
    }
}

/// The monitor gone: the PHY powered down, the TCON stopped and the plane off.
pub fn dark<S: Soc>(soc: &mut S) {
    hdmi::phy_off(soc);
    tcon::disable(soc);
    de33::hide(soc);
}
