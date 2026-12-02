//! 213-DRV-0127, phase 1: the USB-C outputs in display's start and after it, as `USB_C` lets display go. At start, after the
//! HDMI runs: for each USB-C line whose HPD senses a sink, its alternate mode (step 1's batch 15) and its DPCD and EDID
//! read over AUX: the link the firmware trained when the line is the firmware's own screen, or the link display would
//! choose for the sink's preferred mode when no one drives it; nothing of any pipe written, the AUX engine given back as
//! found. After it, both lines' HPDs followed as HPD 1 and 2 are (`hpd::POLL_MS`, settled `hpd::SETTLE_US`): a plug
//! awaited in the alternate mode and read the same way; a plug or unplug of the firmware's screen named, its link's status
//! read, nothing run. Lighting a sink is phase 2's. `tests/display_usbc_host.rs` checks it on a model.

use crate::aux::{self, Line};
use crate::batches::{self, Bus, Out, Store};
use crate::dcn::{field::*, Reg, R};
use crate::dp::{self, dpcd, AltMode, Caps, Status};
use crate::light::{Clock, Engine, Poke};
use crate::setting::{Plan, UsbC};
use crate::{ddc, edid, hpd, timing::Timing};
use core::fmt;

/// What a read of a sink over AUX gave: its receiver capabilities (and the extended field), the link as set (0x100,
/// 0x101), the status (0x200 to 0x207), its power state (0x600), and its EDID or why not.
#[derive(Clone, Copy, Debug)]
pub struct SinkRead { pub base: [u8; 16], pub ext: Option<[u8; 16]>, pub set: [u8; 2], pub status: [u8; 8], pub power: u8, pub edid: Result<ddc::Read, aux::Failure> }
impl SinkRead {
    pub fn caps(&self) -> Caps { Caps::parse(&self.base, self.ext.as_ref()) }
    pub fn link_status(&self) -> Status { let s = &self.status; Status::parse(&[s[2], s[3], s[4], s[5], s[6], s[7]]) }
}

/// The sink's DPCD and EDID over `line`'s AUX, in one session; the EDID's failure does not fail the DPCD's read.
pub fn read_sink<E: Bus + Poke + Clock>(line: Line, store: &Store, e: &mut E, out: &mut dyn Out) -> (Result<SinkRead, aux::Failure>, aux::Session) {
    aux::session(line, store, e, out, |a| {
        let mut r = SinkRead { base: [0; 16], ext: None, set: [0; 2], status: [0; 8], power: 0, edid: Err(aux::Failure::Short { address: 0 }) };
        a.dpcd_read(dpcd::REV, &mut r.base)?;
        if Caps::has_extended(&r.base) { let mut x = [0u8; 16]; a.dpcd_read(dpcd::EXTENDED_RECEIVER_CAPS, &mut x)?; r.ext = Some(x); }
        a.dpcd_read(dpcd::LINK_BW_SET, &mut r.set)?;
        a.dpcd_read(dpcd::SINK_COUNT, &mut r.status)?;
        let mut p = [0u8; 1];
        a.dpcd_read(dpcd::SET_POWER, &mut p)?;
        r.power = p[0];
        let mut bytes = [0u8; aux::EDID_BLOCKS * crate::edid::BLOCK];
        r.edid = a.edid(&mut bytes).map(|blocks| ddc::Read { bytes, blocks });
        Ok(r)
    })
}

/// The alternate mode of `line`'s PHY, read every `dp::ALT_MODE_POLL_US` until it gives DisplayPort lanes, for at most
/// `dp::ALT_MODE_LIMIT_US` (`wait_for_entering_dp_alt_mode`): the mode, and how long it was awaited.
pub fn await_alt_mode<E: Bus + Clock>(line: Line, e: &mut E) -> (Option<AltMode>, u64) {
    let Some(reg) = R::RdpcsPhyCntl6.at(line.phy) else { return (None, 0) };
    let start = e.now_us();
    loop {
        let mode = e.read(reg).map(AltMode::of);
        let waited = e.now_us().saturating_sub(start);
        match mode {
            Some(m) if m.dp => return (Some(m), waited),
            _ if waited >= dp::ALT_MODE_LIMIT_US as u64 => return (mode, waited),
            _ => e.delay_us(dp::ALT_MODE_POLL_US),
        }
    }
}

/// Lines named for an output.
struct Named<'a> { inner: &'a mut dyn Out, name: &'static str }
impl Out for Named<'_> {
    fn line(&mut self, args: fmt::Arguments) { self.inner.line(format_args!("{}: {}", self.name, args)) }
    fn pause(&mut self, ms: u32) { self.inner.pause(ms) }
    fn note(&mut self, args: fmt::Arguments) { self.inner.note(format_args!("{}: {}", self.name, args)) }
    fn part(&mut self) { self.inner.part() }
    fn failed(&mut self) { self.inner.failed() }
}

/// A DPCD revision as major.minor.
struct Rev(u8);
impl fmt::Display for Rev { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{}.{}", self.0 >> 4, self.0 & 0xF) } }
/// Each lane's status nibble (CR_DONE 1, CHANNEL_EQ_DONE 2, SYMBOL_LOCKED 4), lane 0 first.
struct Nibbles([u8; 2]);
impl fmt::Display for Nibbles {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{:X}{:X}{:X}{:X}", self.0[0] & 0xF, self.0[0] >> 4, self.0[1] & 0xF, self.0[1] >> 4) }
}

/// What the read says: in `say`, the session, the sink's capabilities, the link as set and its status, its power; in `out`,
/// its EDID as step 2 describes one. The EDID's preferred timing, when it gives one.
pub fn describe(line: Line, r: &Result<SinkRead, aux::Failure>, s: &aux::Session, say: &mut dyn Out, detail: &mut dyn Out) -> Option<Timing> {
    let mut out = Named { inner: say, name: line.output };
    out.note(format_args!("{}: {} REQUESTS, {} DEFERS, {} RETRIES IN {} US; {} WRITES PUT BACK, {} OF {} REGISTERS AS BATCH 15 READ THEM",
        line.name, s.requests, s.defers, s.retries, s.us, s.restored, s.same, line.restored().len()));
    let r = match r { Ok(r) => r, Err(why) => { out.note(format_args!("ITS DPCD NOT READ: {}", aux::On(line, *why))); return None } };
    let c = r.caps();
    out.note(format_args!("DPCD {}{}: AT MOST {} x {} LANES; ENHANCED FRAMING {}, TPS3 {}, TPS4 {}, DOWN-SPREAD {}; TRAINING INTERVAL {:02X}",
        Rev(c.rev), if r.ext.is_some() { " (EXTENDED)" } else { "" }, dp::rate_name(c.max_rate), c.max_lanes, c.enhanced_framing as u8, c.tps3 as u8,
        c.tps4 as u8, c.downspread as u8, c.rd_interval));
    let st = r.link_status();
    out.note(format_args!("THE LINK AS SET: {} x {} LANES (0x100 {:02X}, 0x101 {:02X}); LANES 0-3 {} (1 CR, 2 EQ, 4 LOCKED), ALIGNED {}; SINK COUNT {}, IRQ {:02X}, POWER {:02X}",
        dp::rate_name(r.set[0]), r.set[1] & 0x1F, r.set[0], r.set[1], Nibbles(st.lanes), st.align & 1, r.status[0] & 0x3F, r.status[1], r.power));
    match &r.edid {
        Ok(read) => ddc::describe(read, &mut Named { inner: detail, name: line.output }).and_then(|e: edid::Edid| e.preferred()),
        Err(why) => { out.note(format_args!("ITS EDID NOT READ OVER AUX: {}", aux::On(line, *why))); None }
    }
}

/// The link display would choose for `mode` on that sink in that alternate mode, in a note.
fn would_be(caps: &Caps, alt: Option<AltMode>, mode: Option<Timing>, out: &mut dyn Out) {
    let (Some(alt), Some(t)) = (alt, mode) else { out.note(format_args!("NO LINK CHOSEN: {}", if alt.is_none() { "THE ALTERNATE MODE NOT READ" } else { "NO MODE FROM ITS EDID" })); return };
    match dp::choose(caps, &alt, t.pixel_khz) {
        Ok(l) => out.note(format_args!("ITS MODE {}x{} AT {} KHZ WOULD GO OVER {} x {} LANES ({} KBIT/S OF {}); NOT LIT IN THIS BUILD (USB_C DPCD)",
            t.h_active, t.v_active, t.pixel_khz, dp::rate_name(l.rate), l.lanes, t.pixel_khz as u64 * dp::BITS_PER_PIXEL as u64, l.capacity_kbps())),
        Err(why) => out.note(format_args!("ITS MODE {}x{} AT {} KHZ: NO LINK CARRIES IT ({:?})", t.h_active, t.v_active, t.pixel_khz, why)),
    }
}

/// Display's start, after the HDMI runs: each USB-C line with a sink read as `USB_C` lets display go. `firmware_phy` is the
/// PHY the firmware's own pipe drives (step 1).
/// Its summary lines go to `say`, the AUX transfers' and the EDID's detail to `out`.
pub fn at_start<E: Bus + Poke + Clock>(plan: &Plan, store: &Store, e: Option<&mut E>, firmware_phy: Option<u8>, say: &mut dyn Out, out: &mut dyn Out) {
    if plan.usb_c == UsbC::Off || store.get(R::AuxArbControl, aux::AUX3.engine).is_none() { return; }
    let mut e = e;
    for line in aux::LINES {
        let mut named = Named { inner: &mut *say, name: line.output };
        let fw = firmware_phy == Some(line.phy);
        if store.field(R::HpdIntStatus, line.hpd, DC_HPD_SENSE) != Some(1) {
            named.note(format_args!("HPD {} SENSES NO SINK{}", line.hpd + 1, if plan.usb_c >= UsbC::Dpcd && plan.hotplug { "; ITS PLUG FOLLOWED" } else { "" }));
            continue;
        }
        let alt = store.get(R::RdpcsPhyCntl6, line.phy).map(AltMode::of);
        let (Some(w), true) = (e.as_deref_mut(), plan.usb_c >= UsbC::Dpcd) else {
            named.note(format_args!("A SINK ON HPD {}{}; ITS DPCD NOT READ (USB_C {})", line.hpd + 1, if fw { ", THE FIRMWARE'S OWN SCREEN" } else { "" }, plan.usb_c.word()));
            continue;
        };
        if fw {
            named.note(format_args!("THE FIRMWARE'S OWN SCREEN (PHY {} DRIVES IT): LEFT AS IT IS; ITS LINK READ OVER {}, NOTHING OF ITS PIPE WRITTEN", LETTER[line.phy as usize], line.name));
        } else {
            named.note(format_args!("A SINK NO ONE DRIVES: READ OVER {}; NOT LIT IN THIS BUILD", line.name));
        }
        let (r, s) = read_sink(line, store, w, &mut Named { inner: &mut *out, name: line.output });
        let mode = describe(line, &r, &s, say, out);
        if let (false, Ok(r)) = (fw, &r) { would_be(&r.caps(), alt, mode, &mut Named { inner: &mut *say, name: line.output }); }
    }
}

const LETTER: [char; 5] = ['A', 'B', 'C', 'D', 'E'];

/// One USB-C line's HPD as followed: its sense register, the sense as last settled, a change seen and since when.
#[derive(Clone, Copy, Debug)]
struct Watch { line: Line, sense: Reg, now: bool, change: Option<(bool, u64)> }

/// Both USB-C lines' HPDs followed after the start (`USB_C` `Dpcd`, with the plan's hot-plug), and the firmware's PHY.
#[derive(Clone, Copy, Debug)]
pub struct Follow { watches: [Option<Watch>; 2], firmware_phy: Option<u8>, pub plugs: u32, pub unplugs: u32 }

impl Follow {
    /// The follower, when the plan follows plugs and reads sinks: each line whose HPD is enabled, its sense now; said in `say`.
    pub fn new<E: Bus>(plan: &Plan, e: &mut E, firmware_phy: Option<u8>, say: &mut dyn Out) -> Option<Follow> {
        let out = say;
        if plan.usb_c < UsbC::Dpcd || !plan.hotplug { return None; }
        let mut watches = [None; 2];
        for (i, line) in aux::LINES.iter().copied().enumerate() {
            let (Some(sense), Some(control)) = (R::HpdIntStatus.at(line.hpd), R::HpdControl.at(line.hpd)) else { continue };
            if e.read(control).map(|v| DC_HPD_EN.get(v)) != Some(1) { out.note(format_args!("{}: HPD {} IS NOT ENABLED: NOT FOLLOWED", line.output, line.hpd + 1)); continue; }
            let Some(now) = e.read(sense).map(|v| DC_HPD_SENSE.get(v) == 1) else { continue };
            watches[i] = Some(Watch { line, sense, now, change: None });
            out.note(format_args!("{}: HPD {} FOLLOWED EVERY {} MS, A CHANGE COUNTED AFTER {} MS: SENSE {}{}", line.output, line.hpd + 1, hpd::POLL_MS, hpd::SETTLE_US / 1000,
                now as u8, if firmware_phy == Some(line.phy) { ", THE FIRMWARE'S OWN SCREEN" } else { "" }));
        }
        watches.iter().any(|w| w.is_some()).then_some(Follow { watches, firmware_phy, plugs: 0, unplugs: 0 })
    }

    /// One poll: each line's sense read; a change that has held `hpd::SETTLE_US` counted, a plug read over AUX. Its summary
    /// lines go to `say`, the reads' detail to `out`.
    pub fn poll<E: Engine>(&mut self, e: &mut E, say: &mut dyn Out, out: &mut dyn Out) {
        for i in 0..self.watches.len() {
            let Some(mut w) = self.watches[i] else { continue };
            let Some(sense) = e.read(w.sense).map(|v| DC_HPD_SENSE.get(v) == 1) else { continue };
            let t = e.now_us();
            w.change = match w.change {
                _ if sense == w.now => None,
                Some((s, since)) if s == sense && t.saturating_sub(since) >= hpd::SETTLE_US => {
                    w.now = sense;
                    if sense { self.plugs += 1; self.plugged(w.line, e, say, out); } else { self.unplugs += 1; self.unplugged(w.line, say); }
                    None
                }
                Some((s, since)) if s == sense => Some((s, since)),
                _ => Some((sense, t)),
            };
            self.watches[i] = Some(w);
        }
    }

    fn unplugged(&self, line: Line, out: &mut dyn Out) {
        let fw = self.firmware_phy == Some(line.phy);
        out.note(format_args!("{}: UNPLUGGED (HPD {}){}", line.output, line.hpd + 1,
            if fw { ": THE FIRMWARE'S OWN SCREEN; NOTHING RUN, ITS PIPE LEFT AS IT IS" } else { "; NOTHING OF IT WAS LIT" }));
    }

    // A plug: batch 15 read again, the alternate mode awaited, the sink read over AUX; the firmware's screen's link status
    // shown (a DisplayPort sink loses its link when unplugged), nothing run.
    fn plugged<E: Engine>(&self, line: Line, e: &mut E, say: &mut dyn Out, out: &mut dyn Out) {
        let fw = self.firmware_phy == Some(line.phy);
        say.note(format_args!("{}: PLUGGED (HPD {}){}", line.output, line.hpd + 1,
            if fw { ": THE FIRMWARE'S OWN SCREEN; NOTHING RUN, ITS LINK NOT TRAINED AGAIN (THE MAINTAINER'S WORD FIRST, 213-DRV-0127)" } else { "" }));
        let mut store = Store::default();
        batches::read_usbc(e, out, &mut store);
        let (alt, waited) = await_alt_mode(line, e);
        let mut named = Named { inner: &mut *say, name: line.output };
        match alt {
            Some(m) if m.dp => named.note(format_args!("THE ALTERNATE MODE AFTER {} US: DISPLAYPORT, FOUR LANES {}, ACK {}, REF CLK {}", waited, m.four_lanes as u8, m.ack as u8, m.ref_clk as u8)),
            Some(m) => named.note(format_args!("NOT IN THE ALTERNATE MODE AFTER {} US (ACK {}, REF CLK {})", waited, m.ack as u8, m.ref_clk as u8)),
            None => named.note(format_args!("ITS PHY'S ALTERNATE MODE COULD NOT BE READ")),
        }
        if !matches!(alt, Some(m) if m.dp) { return; }
        // The sense read again after the wait: batch 15's own may be older than the alternate mode.
        if let Some(v) = R::HpdIntStatus.at(line.hpd).and_then(|r| e.read(r)) { store.set(R::HpdIntStatus, line.hpd, v); }
        let (r, s) = read_sink(line, &store, e, &mut Named { inner: &mut *out, name: line.output });
        let mode = describe(line, &r, &s, say, out);
        if let (false, Ok(r)) = (fw, &r) { would_be(&r.caps(), alt, mode, &mut Named { inner: &mut *say, name: line.output }); }
    }
}

