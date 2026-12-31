// A USB Audio Class 1 device through usb_host (000-DRV-0073): a speaker, microphone or speakerphone such as the
// STM-Speaker. While one is plugged in it takes the gateway's place of the HD Audio codec; the codec comes back when it
// goes. One that only records leaves the output with the codec (205-DRV-0170). Playback goes through the gateway's own queue as packets of a millisecond each, as many frames as the device's
// feedback asks for; capture comes as packets and is kept in whole buffers, as the DMA ring's.
use mind::abi::CAP_KIND_ENDPOINT;
use mind::ipc::Endpoint;
use mind::uac::{self, Framer, Pacer, Setting, FRAME};
use mind::usb::{Host, Interface};

use crate::levels;

/// Where init grants usb_host's client badged for audio: its SLOT_AUDIO_USB (213-KRN-0263).
pub const SLOT_USB: usize = 8;
/// A device not plugged in yet is looked for this often.
pub const LOOK_MS: u64 = 2000;
/// While a stream runs, the gateway looks at it this often: usb_host holds 32 packets, 32 ms.
pub const PUMP_MS: u32 = 4;
const BUFFER_BYTES: usize = super::BUFFER_BYTES;
// The playback queue: as many buffers as the DMA ring; the capture kept for its reader: 64 buffers, 1.3 s.
const QUEUE_BYTES: usize = super::BUFFERS * BUFFER_BYTES;
const KEPT_BYTES: usize = 64 * BUFFER_BYTES;
static mut QUEUE: [u8; QUEUE_BYTES] = [0; QUEUE_BYTES];
static mut KEPT: [u8; KEPT_BYTES] = [0; KEPT_BYTES];
// Packets built a call, and how long a stream that has nothing to play sends silence before it stops.
const PACKETS: usize = 8;
const IDLE_MS: u64 = 1000;
const CLAIMED: usize = 8;
// The interfaces claimed in one look (two or three devices'), and the devices that wait for the one in use to go.
const FOUND: usize = 2 * CLAIMED;
const SPARES: usize = 2;

// A device's streams: the handles of its streaming interfaces and the settings chosen.
struct Attached { name: [u16; 2], playback: Option<(u32, Setting)>, capture: Option<(u32, Setting)>, handles: [u32; CLAIMED], count: usize, high_speed: bool }

pub struct Usb {
    host: Host, attached: Option<Attached>, looked: u64,
    // The devices one set up later took the place of, the latest last: each comes back when that one goes (000-DRV-0080).
    spares: [Option<Attached>; SPARES],
    // Playback: the queue's oldest byte and length; the stream selected; when it last had something to play.
    head: usize, queued: usize, playing: bool, pacer: Pacer, fed_ms: u64, sent: u64, silent: u64, started_ms: u64, fast: bool, told: bool,
    // Capture: the kept bytes (whole frames), an overflow not yet reported.
    capturing: bool, kept_head: usize, kept: usize, lost: bool, framer: Framer, realigned: u32,
    pub out_factor: u32, pub in_factor: u32,
}

impl Usb {
    /// usb_host's audio client, if init granted one; no device yet.
    pub fn open() -> Option<Self> {
        if mind::dev::cap_info(SLOT_USB).0 != CAP_KIND_ENDPOINT { return None; }
        let host = Host::new(Endpoint(SLOT_USB)).ok()?;
        Some(Self { host, attached: None, looked: 0, spares: [const { None }; SPARES], head: 0, queued: 0, playing: false, pacer: Pacer::new(1), fed_ms: 0, sent: 0, silent: 0, started_ms: 0, fast: false, told: false,
                    capturing: false, kept_head: 0, kept: 0, lost: false, framer: Framer::new(), realigned: 0, out_factor: 1 << 15, in_factor: 1 << 15 })
    }

    pub fn attached(&self) -> bool { self.attached.is_some() }
    /// The device in use has a playback stream; one that only records leaves the output with the codec.
    pub fn plays(&self) -> bool { self.attached.as_ref().is_some_and(|a| a.playback.is_some()) }

    /// With no stream running, every LOOK_MS: the device in use is asked for its device descriptor (one that went
    /// answers no more), and usb_host for a device set up since. True when another device is in use now: one set up
    /// later, or, the one in use gone, the one before it. With none left the gateway goes back to the codec.
    pub fn check(&mut self) -> bool {
        if self.attached.is_none() { return self.fall_back(); }
        let now = mind::time::uptime_ms() as u64;
        if self.active() || now < self.looked + LOOK_MS { return false; }
        self.looked = now;
        let first = self.attached.as_ref().map_or(0, |a| a.handles[0]);
        if let Err(e) = self.host.control(first, 0x80, 6, 0x0100, 0, 18) { self.gone(e); return self.fall_back(); }
        self.take_newer()
    }

    /// Claims an audio function's interfaces if usb_host has one, at most every LOOK_MS; true when one is attached now.
    pub fn look(&mut self) -> bool {
        let now = mind::time::uptime_ms() as u64;
        if self.attached.is_some() { return true; }
        if self.looked != 0 && now < self.looked + LOOK_MS { return false; }
        self.looked = now.max(1);
        self.take_newer();
        self.attached.is_some()
    }

    // Every audio interface not ours yet is a device's that usb_host set up since the last look. Each usable device,
    // the earliest set up first, takes the place of the one in use, which waits (000-DRV-0080): the device plugged in
    // last plays, as a headset beside a machine's own USB audio. True when the device in use changed.
    fn take_newer(&mut self) -> bool {
        let mut claimed = [(0u32, Interface::default()); FOUND];
        let mut count = 0;
        while count < FOUND { match self.host.claim() { Ok(c) => { claimed[count] = c; count += 1; } Err(_) => break } }
        let mut changed = false;
        // A handle's high half counts usb_host's set-ups, its low byte names the interface.
        while let Some(device) = claimed[..count].iter().filter(|(h, _)| *h != 0).map(|(h, _)| h & !0xFF).min_by_key(|d| d >> 16) {
            let mut mine = [(0u32, Interface::default()); CLAIMED];
            let mut n = 0;
            for c in claimed[..count].iter_mut().filter(|(h, _)| *h != 0 && h & !0xFF == device) {
                if n < CLAIMED { mine[n] = *c; n += 1; }
                c.0 = 0;
            }
            let Some(found) = self.read(&mine[..n]) else { continue };
            // One that only records does not take the place of one that plays and records.
            if found.playback.is_none() && self.attached.as_ref().is_some_and(|a| a.playback.is_some() && a.capture.is_some()) {
                self.wait(found, "IT ONLY RECORDS, AND THE DEVICE IN USE PLAYS AND RECORDS");
                continue;
            }
            if let Some(before) = self.attached.replace(found) { self.wait(before, "A DEVICE SET UP AFTER IT IS USED"); }
            changed = true;
        }
        // The counts of packets played are the last stream's: they are not another device's.
        if changed { (self.head, self.queued, self.playing, self.capturing, self.kept, self.kept_head, self.sent, self.silent) = (0, 0, false, false, 0, 0, 0, 0); }
        changed
    }

    // A device's audio function from its interfaces `mine`: the settings to use. One with none stays claimed, so it is
    // not looked at again until it is plugged in again.
    fn read(&mut self, mine: &[(u32, Interface)]) -> Option<Attached> {
        let first = *mine.first()?;
        let read = self.host.control(first.0, 0x80, 6, 0x0200, 0, 9).ok().and_then(|_| {
            let total = u16::from_le_bytes([self.host.buffer()[2], self.host.buffer()[3]]).clamp(9, mind::usb::CONTROL_MAX as u16);
            self.host.control(first.0, 0x80, 6, 0x0200, 0, total).ok()
        });
        let function = read.and_then(|got| uac::parse(&self.host.buffer()[..got], (first.1.vendor, first.1.product)));
        let Some(function) = function else {
            mind::println!("[AUDIO] USB {:04X}:{:04X}: NO 16-BIT 48 KHZ SETTING TO USE", first.1.vendor, first.1.product);
            return None;
        };
        let handle_of = |number: u8| mine.iter().find(|(_, i)| i.number == number).map(|(h, _)| *h);
        let playback = function.playback.and_then(|s| handle_of(s.interface).map(|h| (h, s)));
        let capture = function.capture.and_then(|s| handle_of(s.interface).map(|h| (h, s)));
        let mut handles = [0u32; CLAIMED];
        for (i, (h, _)) in mine.iter().enumerate() { handles[i] = *h; }
        let say = |s: Option<(u32, Setting)>| s.map_or((0, 0, 0, 0, false), |(_, s)| (s.interface, s.channels, s.endpoint, s.packet, s.feedback.is_some()));
        let (p, c) = (say(playback), say(capture));
        mind::println!("[AUDIO] USB {:04X}:{:04X} ATTACHED: PLAYBACK {} (INTERFACE {}, {} CHANNELS, ENDPOINT {:02X}, {} BYTES{}), CAPTURE {} (INTERFACE {}, {} CHANNELS, ENDPOINT {:02X}, {} BYTES)",
            first.1.vendor, first.1.product, if playback.is_some() { "YES" } else { "NO" }, p.0, p.1, p.2, p.3, if p.4 { ", FEEDBACK" } else { "" },
            if capture.is_some() { "YES" } else { "NO" }, c.0, c.1, c.2, c.3);
        Some(Attached { name: [first.1.vendor, first.1.product], playback, capture, handles, count: mine.len(), high_speed: first.1.speed >= 3 })
    }

    // The device a later one took the place of waits, its interfaces ours. With no room the earliest waiting is
    // forgotten, its interfaces still claimed: it is not taken again until it is plugged in again.
    fn wait(&mut self, before: Attached, why: &str) {
        mind::println!("[AUDIO] USB {:04X}:{:04X} WAITS: {}", before.name[0], before.name[1], why);
        if self.spares.iter().all(Option::is_some) { self.spares.rotate_left(1); self.spares[SPARES - 1] = None; }
        if let Some(room) = self.spares.iter_mut().find(|s| s.is_none()) { *room = Some(before); }
    }

    // The device in use went: the latest of those that wait takes its place, if it still answers, one that plays before
    // one that only records. True when one did.
    fn fall_back(&mut self) -> bool {
        for (plays, at) in [true, false].into_iter().flat_map(|plays| (0..SPARES).rev().map(move |at| (plays, at))) {
            if self.spares[at].as_ref().is_none_or(|a| a.playback.is_some() != plays) { continue; }
            let Some(a) = self.spares[at].take() else { continue };
            if self.host.control(a.handles[0], 0x80, 6, 0x0100, 0, 18).is_ok() {
                mind::println!("[AUDIO] USB {:04X}:{:04X} AGAIN: THE DEVICE SET UP AFTER IT WENT", a.name[0], a.name[1]);
                self.attached = Some(a);
                (self.head, self.queued, self.playing, self.capturing, self.kept, self.kept_head, self.sent, self.silent) = (0, 0, false, false, 0, 0, 0, 0);
                self.looked = mind::time::uptime_ms() as u64;
                return true;
            }
            for &h in &a.handles[..a.count] { let _ = self.host.release(h); }
        }
        false
    }

    // usb_host refused the device's stream (its controller takes none): the codec again, and the device's interfaces stay
    // claimed, so it is not taken again until it is plugged in again.
    fn refused(&mut self, why: mind::Error) {
        if let Some(a) = self.attached.take() {
            mind::println!("[AUDIO] USB {:04X}:{:04X}: ITS STREAM REFUSED ({:?}): THE CODEC AGAIN UNTIL IT IS PLUGGED IN AGAIN", a.name[0], a.name[1], why);
        }
        (self.playing, self.capturing, self.queued, self.kept) = (false, false, 0, 0);
        self.looked = mind::time::uptime_ms() as u64;
    }

    // The device went away (usb_host refused its handles): the gateway goes back to the codec.
    fn gone(&mut self, why: mind::Error) {
        if let Some(a) = self.attached.take() {
            mind::println!("[AUDIO] USB {:04X}:{:04X} GONE ({:?}): {} PACKETS PLAYED, {} OF THEM SILENCE", a.name[0], a.name[1], why, self.sent, self.silent);
            for &h in &a.handles[..a.count] { let _ = self.host.release(h); }
        }
        (self.playing, self.capturing, self.queued, self.kept, self.looked) = (false, false, 0, 0, 0);
    }


    /// Free buffers of the playback queue, as the DMA ring counts them (one kept as a gap).
    pub fn free(&self) -> usize { ((QUEUE_BYTES - self.queued) / BUFFER_BYTES).min(super::BUFFERS - 1) }
    pub fn active(&self) -> bool { self.playing || self.capturing }

    fn queue() -> &'static mut [u8; QUEUE_BYTES] { unsafe { &mut *core::ptr::addr_of_mut!(QUEUE) } }
    fn kept_area() -> &'static mut [u8; KEPT_BYTES] { unsafe { &mut *core::ptr::addr_of_mut!(KEPT) } }

    // Appends whole frames to the playback queue; the bytes taken.
    fn push(&mut self, pcm: &[u8]) -> usize {
        let take = pcm.len().min(QUEUE_BYTES - self.queued) & !(FRAME - 1);
        let queue = Self::queue();
        let mut at = (self.head + self.queued) % QUEUE_BYTES;
        for chunk in pcm[..take].chunks(QUEUE_BYTES - at) {
            queue[at..at + chunk.len()].copy_from_slice(chunk);
            at = (at + chunk.len()) % QUEUE_BYTES;
        }
        self.queued += take;
        take
    }

    pub fn play(&mut self, pcm: &[u8]) -> usize { let n = self.push(pcm); if n > 0 { self.start(); self.pump(); } n }

    pub fn tone(&mut self, hz: usize, ms: usize, sine: fn(u32) -> i16) -> usize {
        let frames = (super::AUDIO_RATE * ms.min(5000) / 1000).min((QUEUE_BYTES - self.queued) / FRAME);
        let step = (hz.clamp(20, 20_000) as u32) * 64 * 256 / super::AUDIO_RATE as u32;
        let mut phase = 0u32;
        let mut frame = [0u8; FRAME];
        for _ in 0..frames {
            let sample = sine(phase / 256).to_le_bytes(); phase = phase.wrapping_add(step);
            frame[..2].copy_from_slice(&sample); frame[2..].copy_from_slice(&sample);
            self.push(&frame);
        }
        if frames > 0 { self.start(); self.pump(); }
        frames
    }

    /// Flushes the playback queue; the stream stops.
    pub fn reset(&mut self) { self.queued = 0; self.stop_playback(); }

    // An endpoint that takes its sampling frequency by request is told 48 kHz once its setting is selected: SET_CUR of
    // the sampling frequency control (UAC1 5.2.3.2.3.1), as Linux's init_sample_rate_v1. Without it the DEXP's 0573:1573
    // rasped at the rate it had. What the device then says it runs at goes to the log; one that refuses plays on.
    fn rate(&mut self, handle: u32, endpoint: u8) {
        self.host.buffer_mut()[..3].copy_from_slice(&uac::RATE.to_le_bytes()[..3]);
        let set = self.host.control(handle, 0x22, 0x01, 0x0100, endpoint as u16, 3);
        let got = self.host.control(handle, 0xA2, 0x81, 0x0100, endpoint as u16, 3).ok().filter(|&n| n >= 3)
            .map(|_| { let b = self.host.buffer(); u32::from_le_bytes([b[0], b[1], b[2], 0]) });
        match (set, got) {
            (Ok(_), Some(hz)) => mind::println!("[AUDIO] USB ENDPOINT {:02X}: {} HZ ASKED, THE DEVICE SAYS {} HZ", endpoint, uac::RATE, hz),
            (Ok(_), None) => mind::println!("[AUDIO] USB ENDPOINT {:02X}: {} HZ ASKED, THE DEVICE DOES NOT SAY ITS RATE", endpoint, uac::RATE),
            (Err(e), _) => mind::println!("[AUDIO] USB ENDPOINT {:02X}: THE DEVICE REFUSED {} HZ ({:?}), IT SAYS {:?} HZ", endpoint, uac::RATE, e, got),
        }
    }

    // The playback setting selected, so its stream runs.
    fn start(&mut self) {
        if self.playing { return; }
        let Some((handle, s)) = self.attached.as_ref().and_then(|a| a.playback) else { return };
        match self.host.select(handle, s.alternate) {
            Ok(_) => {
                if s.rated { self.rate(handle, s.endpoint); }
                self.playing = true;
                self.pacer = Pacer::new(s.packet as usize / s.frame());
                self.fed_ms = mind::time::uptime_ms() as u64;
                (self.started_ms, self.sent, self.silent, self.fast, self.told) = (self.fed_ms, 0, 0, false, false);
                mind::println!("[AUDIO] USB PLAYBACK STARTED: INTERFACE {} SETTING {}", s.interface, s.alternate);
            }
            Err(e) => { mind::println!("[AUDIO] USB PLAYBACK SETTING {} REFUSED ({:?})", s.alternate, e); if matches!(e, mind::Error::NotFound | mind::Error::Peer) { self.gone(e); } else { self.refused(e); } }
        }
    }

    fn stop_playback(&mut self) {
        if !self.playing { return; }
        self.playing = false;
        if let Some((handle, s)) = self.attached.as_ref().and_then(|a| a.playback) {
            let _ = self.host.select(handle, 0);
            mind::println!("[AUDIO] USB PLAYBACK STOPPED: INTERFACE {}; {} PACKETS SENT, {} OF THEM SILENCE, THE LAST RATE {}.{:03} FRAMES A MS",
                s.interface, self.sent, self.silent, self.pacer.rate() >> 16, (self.pacer.rate() & 0xFFFF) * 1000 >> 16);
        }
    }

    /// The streams' work: the feedback read, packets given while usb_host has room (silence once the queue is empty, and
    /// after IDLE_MS of it the stream stops), the capture's packets kept.
    pub fn pump(&mut self) {
        let Some(a) = self.attached.as_ref() else { return };
        let (playback, capture, high_speed) = (a.playback, a.capture, a.high_speed);
        if let (true, Some((handle, s))) = (self.playing, playback) {
            if let Some((address, _)) = s.feedback {
                let mut rate = None;
                match self.host.isochronous(handle, address, |packet, damaged| { if !damaged { if let Some(r) = uac::feedback(packet, high_speed) { rate = Some(r); } } }) {
                    Ok(_) => if let Some(r) = rate { self.pacer.set(r); },
                    Err(e) => { self.gone(e); return; }
                }
            }
            if let Err(e) = self.feed(handle, s) { self.gone(e); return; }
        }
        if let (true, Some((handle, s))) = (self.capturing, capture) {
            match self.host.isochronous(handle, s.endpoint, |_, _| {}) {
                // The packets stay in the client buffer after the call, each after its two length bytes.
                Ok(written) => {
                    let mut at = 0;
                    let mut wire = [0u8; 1024];
                    while at + 2 <= written {
                        let buffer = self.host.buffer();
                        let head = u16::from_le_bytes([buffer[at], buffer[at + 1]]);
                        // Packets lost of a stream cut anywhere: where its frames begin is not known any more.
                        if s.split && head & 0x8000 != 0 { self.realign(handle, s); break; }
                        let length = (head & 0x7FFF) as usize;
                        if at + 2 + length > written { break; }
                        let n = length.min(wire.len());
                        wire[..n].copy_from_slice(&buffer[at + 2..at + 2 + n]);
                        at += 2 + length;
                        self.keep(&wire[..n], s);
                    }
                }
                Err(e) => self.gone(e),
            }
        }
    }

    // Packets for the playback stream while usb_host takes them, ROUNDS calls at most: a host that takes packets faster
    // than a millisecond each (its transfers end at once) cannot hold the gateway here.
    fn feed(&mut self, handle: u32, s: Setting) -> mind::Result<()> {
        for _ in 0..ROUNDS {
            let now = mind::time::uptime_ms() as u64;
            // Two seconds in, what went: a stream that does not move shows here.
            if !self.told && now >= self.started_ms + 2000 {
                self.told = true;
                mind::println!("[AUDIO] USB PLAYBACK 2 S IN: {} PACKETS TAKEN ({} SILENCE), {} BYTES QUEUED, RATE {}.{:03} FRAMES A MS",
                    self.sent, self.silent, self.queued, self.pacer.rate() >> 16, (self.pacer.rate() & 0xFFFF) * 1000 >> 16);
            }
            // Packets go out one a millisecond: many more than the time since the start is a host that does not send them.
            if !self.fast && self.sent > now.saturating_sub(self.started_ms) + 2 * STREAM_PACKETS {
                self.fast = true;
                mind::println!("[AUDIO] USB PLAYBACK: {} PACKETS TAKEN IN {} MS: THE HOST ENDS THEM FASTER THAN THEY CAN GO OUT", self.sent, now - self.started_ms);
            }
            // Up to PACKETS packets at the buffer's start: two length bytes each, then the samples on the wire. A
            // packet's frames, or SILENT for one of silence.
            let mut at = 0;
            let mut built = [0usize; PACKETS];
            let mut count = 0;
            let mut taken_frames = 0; // the queue's frames in the packets built so far
            while count < PACKETS {
                let want = self.pacer.next();
                let frames = want.min(self.queued / FRAME - taken_frames);
                let silent = frames == 0;
                if silent && now > self.fed_ms + IDLE_MS { break; }
                let wire_frames = if silent { want } else { frames };
                let bytes = wire_frames * s.frame();
                let mut stereo = [0u8; 256 * FRAME];
                if !silent {
                    let start = (self.head + taken_frames * FRAME) % QUEUE_BYTES;
                    for f in 0..frames { let from = (start + f * FRAME) % QUEUE_BYTES; stereo[f * FRAME..(f + 1) * FRAME].copy_from_slice(&Self::queue()[from..from + FRAME]); }
                    levels::scale_bytes(&mut stereo[..frames * FRAME], self.out_factor);
                }
                let out = &mut self.host.buffer_mut()[at..at + 2 + bytes];
                out[..2].copy_from_slice(&(bytes as u16).to_le_bytes());
                uac::to_wire(&stereo[..wire_frames * FRAME], s.channels, &mut out[2..]);
                built[count] = if silent { SILENT } else { frames };
                if !silent { taken_frames += frames; }
                count += 1;
                at += 2 + bytes;
            }
            if count == 0 { self.stop_playback(); return Ok(()); }
            let taken = self.host.isochronous_out(handle, s.endpoint, 0, at)?;
            // The frames of the packets taken leave the queue; those not taken are built again next time, and the
            // pacer's frames for them are given back by building them anew (a frame at most is lost to its fraction).
            let (mut walked, mut used) = (0, 0);
            for &f in &built[..count] {
                if walked >= taken { break; }
                let length = u16::from_le_bytes([self.host.buffer()[walked], self.host.buffer()[walked + 1]]) as usize;
                walked += 2 + length;
                self.sent += 1;
                if f == SILENT { self.silent += 1; } else { used += f; self.fed_ms = now; }
            }
            self.head = (self.head + used * FRAME) % QUEUE_BYTES;
            self.queued -= used * FRAME;
            if taken < at { return Ok(()); }
        }
        Ok(())
    }

    // A capture packet into the kept ring as the gateway's stereo frames; a full ring drops the oldest buffer.
    fn keep(&mut self, wire: &[u8], s: Setting) {
        let mut stereo = [0u8; 512 * FRAME / 2 + FRAME];
        let n = if s.split { self.framer.whole(wire, &mut stereo) } else { uac::from_wire(wire, s.channels, &mut stereo) };
        levels::scale_bytes(&mut stereo[..n], self.in_factor);
        let kept = Self::kept_area();
        for &b in &stereo[..n] {
            if self.kept == KEPT_BYTES { self.kept_head = (self.kept_head + BUFFER_BYTES) % KEPT_BYTES; self.kept -= BUFFER_BYTES; self.lost = true; }
            kept[(self.kept_head + self.kept) % KEPT_BYTES] = b;
            self.kept += 1;
        }
    }

    // A `split` capture that lost packets begins again: only a stream's start says where its frames begin. Without this
    // the left and right channels could change places until the capture's end (205-DRV-0170).
    fn realign(&mut self, handle: u32, s: Setting) {
        let begun = self.host.select(handle, 0).and_then(|_| self.host.select(handle, s.alternate));
        if let Err(e) = begun { mind::println!("[AUDIO] USB CAPTURE: PACKETS LOST, AND ITS STREAM DID NOT BEGIN AGAIN ({:?})", e); self.gone(e); return; }
        if s.rated { self.rate(handle, s.endpoint); }
        (self.framer, self.lost, self.realigned) = (Framer::new(), true, self.realigned + 1);
        if self.realigned == 1 { mind::println!("[AUDIO] USB CAPTURE: PACKETS LOST: ITS STREAM BEGAN AGAIN, SO THAT ITS FRAMES STAY WHOLE"); }
    }
    pub fn record_start(&mut self) -> bool {
        let Some((handle, s)) = self.attached.as_ref().and_then(|a| a.capture) else { return false };
        if self.capturing { return true; }
        match self.host.select(handle, s.alternate) {
            Ok(_) => { if s.rated { self.rate(handle, s.endpoint); } (self.capturing, self.kept, self.kept_head, self.lost, self.framer, self.realigned) = (true, 0, 0, false, Framer::new(), 0); true }
            Err(e) => { mind::println!("[AUDIO] USB CAPTURE SETTING {} REFUSED ({:?})", s.alternate, e); if matches!(e, mind::Error::NotFound | mind::Error::Peer) { self.gone(e); } else { self.refused(e); } false }
        }
    }
    pub fn record_stop(&mut self) {
        (self.kept, self.lost) = (0, false); // what is left goes to no later reader
        if !self.capturing { return; }
        self.capturing = false;
        if self.realigned > 1 { mind::println!("[AUDIO] USB CAPTURE: ITS STREAM BEGAN AGAIN {} TIMES AFTER LOST PACKETS", self.realigned); }
        if let Some((handle, _)) = self.attached.as_ref().and_then(|a| a.capture) { let _ = self.host.select(handle, 0); }
    }
    /// Whole buffers of the kept capture into `out`; (bytes, an overflow since the last read).
    pub fn record_read(&mut self, out: &mut [u8]) -> (usize, bool) {
        self.pump();
        let take = (self.kept / BUFFER_BYTES).min(out.len() / BUFFER_BYTES) * BUFFER_BYTES;
        let kept = Self::kept_area();
        for (i, b) in out[..take].iter_mut().enumerate() { *b = kept[(self.kept_head + i) % KEPT_BYTES]; }
        self.kept_head = (self.kept_head + take) % KEPT_BYTES;
        self.kept -= take;
        (take, core::mem::take(&mut self.lost))
    }
}

// A packet of silence among those built.
const SILENT: usize = usize::MAX;
// Calls of isochronous-out a pump at most, and the packets usb_host holds for a stream.
const ROUNDS: usize = 8;
const STREAM_PACKETS: u64 = 32;
