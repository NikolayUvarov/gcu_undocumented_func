//! The classic HID host (HID Profile 1.1): a keyboard's or mouse's control channel (PSM 0x0011) and interrupt channel
//! (0x0013), the boot protocol set on each connection, and its input reports handed up as `usb_hid` takes a USB
//! device's: a boot keyboard's 8 bytes, a boot mouse's buttons, X, Y and wheel.
//!
//! An Apple Magic Trackpad (700-BLT-0013) is told by its Device ID, asked over SDP when the control channel opens. It is
//! then put in the report protocol and sent the feature report that turns its touch reports on, as Linux's
//! hid-magicmouse does (v6.12, its facts only), and its touch reports go up whole for `libmind::hid::MagicTrackpad`. If a
//! pointer report comes instead, `TOUCH_MS` after the switch, or the trackpad does not answer, it is put back in the boot
//! protocol: the pointer works without gestures.
use crate::ctl::Ctl;
use crate::l2cap::{self, Channels};
use crate::sdp::{self, Answer, DeviceId};
use crate::stack::{Ups, UP_KEYBOARD, UP_POINTER, UP_TOUCH};

/// HIDP message types (the header's high four bits) and parameters.
pub const HANDSHAKE: u8 = 0x0;
pub const CONTROL: u8 = 0x1;
pub const SET_REPORT: u8 = 0x5;
pub const SET_PROTOCOL: u8 = 0x7;
pub const DATA: u8 = 0xA;
pub const INPUT: u8 = 0x1;
pub const OUTPUT: u8 = 0x2;
pub const FEATURE: u8 = 0x3;
pub const BOOT: u8 = 0;
pub const REPORT: u8 = 1;
pub const VIRTUAL_CABLE_UNPLUG: u8 = 0x5;
/// Boot protocol report IDs.
pub const KEYBOARD: u8 = 1;
pub const MOUSE: u8 = 2;
pub const HOSTS: usize = 2;
/// How long the device may take to answer a request on its control channel.
pub const ANSWER_MS: u64 = 3_000;
/// The Magic Trackpads' touch reports: the first's, two of its reports in one, the second's.
pub const TOUCH_REPORTS: [u8; 3] = [0x28, 0xF7, 0x31];
/// How long after the switch a pointer report may come before touch reports do.
pub const TOUCH_MS: u64 = 2_000;

/// The Apple trackpads whose touch reports are asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pad { Magic, Magic2 }

impl Pad {
    /// Which one a Device ID names: product 030E or 0265 of Apple's (the first gives the USB-IF's vendor ID 05AC, the
    /// second the Bluetooth SIG's 004C).
    pub fn of(id: DeviceId) -> Option<Pad> {
        if !matches!(id.vendor, 0x05AC | 0x004C) { return None; }
        match id.product { 0x030E => Some(Pad::Magic), 0x0265 => Some(Pad::Magic2), _ => None }
    }
    /// The feature report (its ID first) whose SET_REPORT turns the touch reports on.
    pub fn multitouch(self) -> &'static [u8] { match self { Pad::Magic => &[0xD7, 0x01], Pad::Magic2 => &[0xF1, 0x02, 0x01] } }
    pub fn name(self) -> &'static str { match self { Pad::Magic => "A MAGIC TRACKPAD", Pad::Magic2 => "A MAGIC TRACKPAD 2" } }
}

/// The request on the control channel awaiting its handshake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask { Boot, Report, Multitouch }

/// How far a trackpad's touch reports are: not asked for (not a trackpad, or not known yet), asked for, the switch
/// answered at a time and touch reports awaited, coming, or given up for the boot protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch { Off, Asked, Waiting(u64), On, Boot }

#[derive(Clone, Copy, Debug)]
pub struct Device {
    pub handle: u16, pub control: Option<u16>, pub interrupt: Option<u16>, pub boot: bool, pub asked: Option<(Ask, u64)>, pub keys: bool, pub reports: u32,
    /// Its Device ID being asked, the answer, the trackpad it names and its touch reports.
    pub query: Option<sdp::Query>, pub id: Option<DeviceId>, pub pad: Option<Pad>, pub touch: Touch,
}

pub struct Hosts { pub list: [Option<Device>; HOSTS] }

impl Default for Hosts { fn default() -> Self { Self::new() } }

/// A request on the device's control channel, awaited.
fn ask(ctl: &mut Ctl, chans: &Channels, d: &mut Device, what: Ask, message: &[&[u8]]) {
    let Some(c) = d.control else { return };
    d.asked = Some((what, ctl.now));
    chans.send(ctl, d.handle, c, message);
}

/// A trackpad known: the report protocol first, its touch reports' switch after.
fn ask_touch(ctl: &mut Ctl, chans: &Channels, d: &mut Device) {
    if d.pad.is_none() || d.touch != Touch::Off || d.asked.is_some() { return; }
    d.touch = Touch::Asked;
    ask(ctl, chans, d, Ask::Report, &[&[SET_PROTOCOL << 4 | REPORT]]);
}

/// Touch reports not coming: the boot protocol again, said once.
fn boot_again(ctl: &mut Ctl, chans: &Channels, d: &mut Device, why: &str) {
    d.touch = Touch::Boot;
    ctl.say(format_args!("HID {:03X}: {}: THE BOOT PROTOCOL AGAIN, A POINTER WITHOUT GESTURES", d.handle, why));
    ask(ctl, chans, d, Ask::Boot, &[&[SET_PROTOCOL << 4 | BOOT]]);
}

impl Hosts {
    pub const fn new() -> Self { Self { list: [None; HOSTS] } }

    fn at(&mut self, handle: u16) -> Option<&mut Device> { self.list.iter_mut().flatten().find(|d| d.handle == handle) }

    fn add(&mut self, handle: u16) -> Option<&mut Device> {
        if self.at(handle).is_none() {
            let slot = self.list.iter_mut().find(|d| d.is_none())?;
            *slot = Some(Device { handle, control: None, interrupt: None, boot: false, asked: None, keys: false, reports: 0, query: None, id: None, pad: None, touch: Touch::Off });
        }
        self.at(handle)
    }

    /// A secure link to a HID device that opened nothing: our control channel first.
    pub fn start(&mut self, ctl: &mut Ctl, chans: &mut Channels, handle: u16) {
        if chans.find(handle, l2cap::PSM_HID_CONTROL).is_some() || self.add(handle).is_none() { return; }
        chans.connect(ctl, handle, l2cap::PSM_HID_CONTROL);
    }

    pub fn opened(&mut self, ctl: &mut Ctl, chans: &mut Channels, handle: u16, local: u16, psm: u16, initiator: bool) {
        let Some(d) = self.add(handle) else { chans.disconnect(ctl, handle, local); return };
        if psm == l2cap::PSM_HID_CONTROL {
            d.control = Some(local);
            // Boot protocol on every connection: the reports have the layout usb_hid reads.
            ask(ctl, chans, d, Ask::Boot, &[&[SET_PROTOCOL << 4 | BOOT]]);
            if initiator && d.interrupt.is_none() { chans.connect(ctl, handle, l2cap::PSM_HID_INTERRUPT); }
            // Its Device ID, which tells an Apple trackpad.
            if d.id.is_none() && d.query.is_none() { d.query = chans.connect(ctl, handle, l2cap::PSM_SDP).map(sdp::Query::new); }
        } else {
            d.interrupt = Some(local);
            ctl.say(format_args!("HID {:03X}: READY", handle));
        }
    }

    pub fn refused(&mut self, ctl: &mut Ctl, chans: &mut Channels, handle: u16) {
        let Some(d) = self.at(handle) else { return };
        if let Some(c) = d.control { chans.disconnect(ctl, handle, c); }
        ctl.say(format_args!("HID {:03X}: ITS CHANNELS NOT OPENED", handle));
        self.drop(handle);
    }

    fn drop(&mut self, handle: u16) { for s in self.list.iter_mut() { if s.is_some_and(|d| d.handle == handle) { *s = None; } } }

    /// Held keys let go when a keyboard goes, a trackpad's touches forgotten.
    fn release(ups: &mut Ups, d: &Device) {
        if d.keys { ups.push(UP_KEYBOARD, &[0; 8]); }
        if d.pad.is_some() { ups.push(UP_TOUCH, &[]); }
    }

    pub fn closed(&mut self, ctl: &mut Ctl, chans: &mut Channels, ups: &mut Ups, handle: u16, local: u16) {
        let Some(d) = self.at(handle) else { return };
        if d.interrupt == Some(local) { d.interrupt = None; }
        if d.control == Some(local) { d.control = None; }
        if d.control.is_none() && d.interrupt.is_none() {
            let d = *d;
            Self::release(ups, &d);
            ctl.say(format_args!("HID {:03X}: CLOSED AFTER {} REPORTS", handle, d.reports));
            self.drop(handle);
        } else if let (Some(c), None) = (d.control, d.interrupt) {
            // The interrupt channel gone alone: the control channel follows (HID 1.1, 5.2.2).
            chans.disconnect(ctl, handle, c);
        }
    }

    pub fn link_down(&mut self, handle: u16, ups: &mut Ups) {
        if let Some(d) = self.at(handle).copied() { Self::release(ups, &d); }
        self.drop(handle);
    }

    /// Our SDP channel to a HID device open: its Device ID asked.
    pub fn sdp_opened(&mut self, ctl: &mut Ctl, chans: &Channels, handle: u16, local: u16) {
        let Some(q) = self.at(handle).and_then(|d| d.query.as_mut()).filter(|q| q.local == local) else { return };
        q.ask(ctl, chans, handle, &[0]);
    }

    /// An answer on our SDP channel; at its end the channel closed and, for a trackpad, its touch reports asked for.
    pub fn sdp_data(&mut self, ctl: &mut Ctl, chans: &mut Channels, handle: u16, local: u16, p: &[u8]) {
        let Some(d) = self.at(handle) else { return };
        let Some(q) = d.query.as_mut().filter(|q| q.local == local) else { return };
        let Answer::Done(id) = q.answer(ctl, chans, handle, p) else { return };
        d.query = None;
        chans.disconnect(ctl, handle, local);
        (d.id, d.pad) = (id, id.and_then(Pad::of));
        match (id, d.pad) {
            (Some(i), pad) => ctl.say(format_args!("HID {:03X}: DEVICE ID {:04X}:{:04X}, VERSION {:04X} ({}): {}", handle, i.vendor, i.product, i.version,
                match i.source { 1 => "BLUETOOTH SIG VENDOR ID", 2 => "USB-IF VENDOR ID", _ => "VENDOR ID OF NO SOURCE NAMED" },
                pad.map_or("THE BOOT PROTOCOL KEPT", |p| p.name()))),
            (None, _) => ctl.say(format_args!("HID {:03X}: NO DEVICE ID IN ITS ANSWER: THE BOOT PROTOCOL KEPT", handle)),
        }
        ask_touch(ctl, chans, d);
    }

    /// Our SDP channel not opened, or closed before its answer: no Device ID, the boot protocol kept.
    pub fn sdp_gone(&mut self, ctl: &mut Ctl, handle: u16, local: Option<u16>) {
        let Some(d) = self.at(handle).filter(|d| d.query.is_some_and(|q| local.is_none_or(|l| q.local == l))) else { return };
        d.query = None;
        ctl.say(format_args!("HID {:03X}: ITS DEVICE ID NOT READ (NO SDP CHANNEL): THE BOOT PROTOCOL KEPT", handle));
    }

    pub fn data(&mut self, ctl: &mut Ctl, chans: &mut Channels, ups: &mut Ups, handle: u16, local: u16, p: &[u8]) {
        let now = ctl.now;
        let Some(d) = self.at(handle) else { return };
        let Some(&head) = p.first() else { return };
        let (kind, param) = (head >> 4, head & 0x0F);
        if d.control == Some(local) {
            match kind {
                HANDSHAKE if d.asked.is_some() => {
                    let (what, _) = d.asked.take().unwrap();
                    match what {
                        Ask::Boot => {
                            d.boot = param == 0;
                            ctl.say(format_args!("HID {:03X}: BOOT PROTOCOL {}{}", handle, if param == 0 { "SET" } else { "REFUSED (ITS REPORTS AS THEY ARE)" }, if d.touch == Touch::Boot { " AGAIN" } else { "" }));
                            // A trackpad known meanwhile: its touch reports next.
                            ask_touch(ctl, chans, d);
                        }
                        Ask::Report if param == 0 => {
                            d.boot = false;
                            if let Some(pad) = d.pad { ask(ctl, chans, d, Ask::Multitouch, &[&[SET_REPORT << 4 | FEATURE], pad.multitouch()]); }
                        }
                        Ask::Report => {
                            d.touch = Touch::Boot;
                            ctl.say(format_args!("HID {:03X}: THE REPORT PROTOCOL REFUSED (HANDSHAKE {:X}): THE BOOT PROTOCOL KEPT, A POINTER WITHOUT GESTURES", handle, param));
                        }
                        // Some answer an error and switch all the same (Linux's hid-magicmouse): the reports tell.
                        Ask::Multitouch => {
                            ctl.say(format_args!("HID {:03X}: TOUCH REPORTS ASKED FOR (HANDSHAKE {:X})", handle, param));
                            if d.touch == Touch::Asked { d.touch = Touch::Waiting(now); }
                        }
                    }
                }
                CONTROL if param == VIRTUAL_CABLE_UNPLUG => {
                    ctl.say(format_args!("HID {:03X}: THE DEVICE UNPLUGGED ITS VIRTUAL CABLE", handle));
                    if let Some(c) = d.control { chans.disconnect(ctl, handle, c); }
                }
                _ => {}
            }
            return;
        }
        if d.interrupt != Some(local) || kind != DATA || param != INPUT || p.len() < 2 { return; }
        d.reports += 1;
        let report = &p[1..];
        if d.pad.is_some() && TOUCH_REPORTS.contains(&report[0]) {
            if matches!(d.touch, Touch::Asked | Touch::Waiting(_)) {
                d.touch = Touch::On;
                ctl.say(format_args!("HID {:03X}: TOUCH REPORTS ON: {:02X?}", handle, &report[..report.len().min(13)]));
            }
            ups.push(UP_TOUCH, report);
        } else {
            // A pointer's report long after the switch, and no touches: the trackpad did not take it.
            if let Touch::Waiting(since) = d.touch {
                if report.len() >= 4 && now >= since + TOUCH_MS { boot_again(ctl, chans, d, "NO TOUCH REPORTS, A POINTER REPORT INSTEAD"); }
            }
            match report[0] {
                KEYBOARD if report.len() >= 9 => { d.keys = true; ups.push(UP_KEYBOARD, &report[1..9]); }
                MOUSE if report.len() >= 4 => { let n = report.len().min(8); ups.push(UP_POINTER, &report[1..n]); }
                _ => {}
            }
        }
        if d.reports == 1 { ctl.say(format_args!("HID {:03X}: FIRST REPORT {:02X?}", handle, &report[..report.len().min(10)])); }
    }

    /// A keyboard's lights (the output report's byte: Num, Caps, Scroll Lock bits) on its interrupt channel.
    pub fn lights(&self, ctl: &mut Ctl, chans: &Channels, report: u8) {
        for d in self.list.iter().flatten().filter(|d| d.keys) {
            if let Some(i) = d.interrupt { chans.send(ctl, d.handle, i, &[&[DATA << 4 | OUTPUT, KEYBOARD, report]]); }
        }
    }

    /// A request unanswered: Set Protocol (boot), the reports taken as they come; a trackpad's switch, the boot protocol again.
    pub fn tick(&mut self, ctl: &mut Ctl, chans: &mut Channels) {
        for d in self.list.iter_mut().flatten() {
            let Some((what, _)) = d.asked.filter(|&(_, at)| ctl.now > at + ANSWER_MS) else { continue };
            d.asked = None;
            match what {
                Ask::Boot => { ctl.say(format_args!("HID {:03X}: SET PROTOCOL NOT ANSWERED", d.handle)); ask_touch(ctl, chans, d); }
                // Touch reports came all the same.
                Ask::Report | Ask::Multitouch if d.touch == Touch::On => {}
                Ask::Report => boot_again(ctl, chans, d, "THE REPORT PROTOCOL NOT ANSWERED"),
                Ask::Multitouch => boot_again(ctl, chans, d, "THE SWITCH TO TOUCH REPORTS NOT ANSWERED"),
            }
        }
    }
}
