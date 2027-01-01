// Intel High Definition Audio (551-DRV-0010): the controller (CORB/RIRB for codec verbs, one output and one input
// stream over cyclic buffer lists) and the first codec's paths: an output pin (speaker, headphone or line out) fed by a
// DAC, and an input pin (microphone or line in) feeding an ADC. Streams run cyclically, so played buffers are cleared
// and the play position is read from LPIB, by the interrupt or by the gateway's polling.
use mind::dev::Mmio;
use mind::mem::Mapping;
use crate::dry::Dry;
use crate::kept::{Follower, Kept, BUFFER_BYTES};
use crate::levels::{self, Amp};
use crate::tail::Tail;
use crate::codec::{self, Widget, MIXER, PIN, VENDOR, HEADPHONE, MICROPHONE};

pub const BUFFERS: usize = 32;
pub const CAPTURE_BUFFERS: usize = 16;
const CAPTURE_MS: u64 = (CAPTURE_BUFFERS * BUFFER_BYTES * 1000 / (mind::abi::AUDIO_RATE * 4)) as u64;
// DMA layout: playback ring, capture ring, then a page each for the two buffer lists and CORB with RIRB.
const CAPTURE_AT: usize = BUFFERS * BUFFER_BYTES;
const OUT_LIST: usize = CAPTURE_AT + CAPTURE_BUFFERS * BUFFER_BYTES;
const IN_LIST: usize = OUT_LIST + 4096;
const CORB_AT: usize = IN_LIST + 4096;
const RIRB_AT: usize = CORB_AT + 1024;
pub const DMA_BYTES: usize = CORB_AT + 4096;

// Controller registers.
const GCAP: usize = 0x00; const GCTL: usize = 0x08; const STATESTS: usize = 0x0E; const INTCTL: usize = 0x20; const INTSTS: usize = 0x24;
const CORBLBASE: usize = 0x40; const CORBUBASE: usize = 0x44; const CORBWP: usize = 0x48; const CORBRP: usize = 0x4A; const CORBCTL: usize = 0x4C; const CORBSIZE: usize = 0x4E;
const RIRBLBASE: usize = 0x50; const RIRBUBASE: usize = 0x54; const RIRBWP: usize = 0x58; const RINTCNT: usize = 0x5A; const RIRBCTL: usize = 0x5C; const RIRBSTS: usize = 0x5D; const RIRBSIZE: usize = 0x5E;
// Stream descriptor registers, from the descriptor's base.
const SD_CTL: usize = 0x00; const SD_STS: usize = 0x03; const SD_LPIB: usize = 0x04; const SD_CBL: usize = 0x08; const SD_LVI: usize = 0x0C; const SD_FMT: usize = 0x12; const SD_BDPL: usize = 0x18; const SD_BDPU: usize = 0x1C;
const FORMAT: u16 = 0x0011; // 48 kHz, 16 bits, 2 channels
const OUT_TAG: u32 = 1; const IN_TAG: u32 = 2;

const WIDGETS: usize = 96;
const SUMMARY: usize = 160; // the codec's line in the log
// The dump's lines a second: logd takes 64 a second from a sender (logd/src/ring.rs), and the gateway logs others.
const DUMP_RATE: usize = 40;
// The other speaker pins of the speaker's association play only in a build with MIND_AUDIO_COMPANIONS set (551-DRV-0056):
// the MacBook Pro's 0xA alone plays its stereo pair, and what 0xB adds is to be heard first.
const COMPANIONS: bool = option_env!("MIND_AUDIO_COMPANIONS").is_some();

pub struct Hda {
    regs: Mmio, ring: Mapping, physical: u64, codec: u32, afg: u8, rirb_read: usize, corb_entries: usize, rirb_entries: usize,
    out_sd: usize, in_sd: usize,
    // Playback: the next buffer to fill, the buffers queued and not yet played, the last position seen, the end of the
    // sound queued.
    head: usize, queued: usize, played: usize, started: bool, tail: Tail, dry: Dry,
    // Capture: the gateway's place in the ring, and what it keeps for its reader (kept.rs).
    capture: bool, follower: Follower, pub kept: Kept,
    pub interrupts: usize, pub has_input: bool, pub summary: [u8; SUMMARY], pub summary_len: usize,
    // The levels (000-DRV-0057): the amplifier each side's level sets, if the paths have one, and the samples' factors
    // where they do not (Q15).
    pub out_amp: Option<Control>, pub in_amp: Option<Control>, pub boost_amp: Option<Control>, pub out_factor: u32, pub in_factor: u32,
    // The headphone jack watched beside the speakers; the amplifiers that follow the volume on the other speakers' and
    // the headphones' paths (551-DRV-0056).
    jack: Option<codec::Jack>, pub followers: [Option<Control>; codec::SPEAKERS],
}

/// An amplifier a level sets: its widget, output or input (and the connection), its range, whether it mutes.
#[derive(Clone, Copy)]
pub struct Control { pub nid: u8, pub output: bool, pub index: u8, pub amp: Amp, pub mute: bool }

// A node of the list by its ID; the paths hold only nodes from it.
fn node(list: &[Widget], nid: u8) -> Widget { list.iter().find(|w| w.nid == nid).copied().unwrap_or_default() }

fn put(summary: &mut [u8; SUMMARY], len: &mut usize, args: core::fmt::Arguments) {
    let mut text = mind::util::FixedBuf::<SUMMARY>::new();
    let _ = core::fmt::Write::write_fmt(&mut text, args);
    for &b in text.as_bytes() { if *len < summary.len() { summary[*len] = b; *len += 1; } }
}

impl Hda {
    /// The controller in the MMIO capability `slot` with the DMA region `dma`; None if it does not answer.
    pub fn init(slot: usize, dma: usize, kept: Kept) -> Option<Self> {
        let regs = Mmio::map(slot).ok()?;
        let ring = Mapping::new(dma).ok()?;
        let physical = mind::mem::dma_physical(dma).ok()? as u64;
        if ring.len() < DMA_BYTES { mind::println!("[AUDIO] HDA: DMA REGION TOO SMALL"); return None; }
        let gcap = regs.read16(GCAP);
        let (inputs, outputs) = (((gcap >> 8) & 0xF) as usize, ((gcap >> 12) & 0xF) as usize);
        if outputs == 0 { mind::println!("[AUDIO] HDA: NO OUTPUT STREAM"); return None; }
        // Controller reset: CRST low, then high, then time for the codecs to report themselves.
        regs.write32(GCTL, regs.read32(GCTL) & !1);
        for _ in 0..1000 { if regs.read32(GCTL) & 1 == 0 { break; } mind::time::sleep(1); }
        regs.write32(GCTL, regs.read32(GCTL) | 1);
        for _ in 0..1000 { if regs.read32(GCTL) & 1 != 0 { break; } mind::time::sleep(1); }
        mind::time::sleep(10);
        let codecs = regs.read16(STATESTS);
        if codecs == 0 { mind::println!("[AUDIO] HDA: NO CODEC"); return None; }
        mind::println!("[AUDIO] HDA: VERSION {}.{}, {} INPUT AND {} OUTPUT STREAMS, CODECS {:#06b}, 64-BIT {}", regs.read8(0x03), regs.read8(0x02), inputs, outputs, codecs, gcap & 1);
        let mut hda = Self { regs, ring, physical, codec: codecs.trailing_zeros(), afg: 1, rirb_read: 0, corb_entries: 256, rirb_entries: 256,
            out_sd: 0x80 + inputs * 0x20, in_sd: 0x80, head: 0, queued: 0, played: 0, started: false, tail: Tail::default(), dry: Dry::default(),
            capture: false, follower: Follower::default(), kept, interrupts: 0, has_input: inputs > 0, summary: [0; SUMMARY], summary_len: 0,
            out_amp: None, in_amp: None, boost_amp: None, out_factor: 1 << 15, in_factor: 1 << 15, jack: None, followers: [None; codec::SPEAKERS] };
        hda.ring.as_mut_slice()[CAPTURE_AT..DMA_BYTES].fill(0);
        hda.ring.as_mut_slice()[..CAPTURE_AT].fill(0);
        hda.start_corb();
        let Some(vendor) = hda.parameter(0, 0) else {
            mind::println!("[AUDIO] HDA: THE CODEC DOES NOT ANSWER (CORBRP {} RIRBWP {})", hda.regs.read16(CORBRP), hda.regs.read16(RIRBWP));
            hda.halt();
            return None;
        };
        let revision = hda.parameter(0, 2).unwrap_or(0);
        let (mut summary, mut len) = ([0u8; SUMMARY], 0);
        put(&mut summary, &mut len, format_args!("CODEC {} {:04X}:{:04X} REVISION {:08X}", hda.codec, vendor >> 16, vendor & 0xFFFF, revision));
        let found = hda.configure(&mut summary, &mut len);
        hda.summary = summary; hda.summary_len = len;
        if !found { mind::println!("[AUDIO] HDA: {}; NO OUTPUT PATH", core::str::from_utf8(&hda.summary[..hda.summary_len]).unwrap_or("?")); hda.halt(); return None; }
        hda.program(hda.out_sd, OUT_LIST, BUFFERS, OUT_TAG, 0);
        if hda.has_input { hda.program(hda.in_sd, IN_LIST, CAPTURE_BUFFERS, IN_TAG, CAPTURE_AT); }
        // Interrupts on buffer completion for both streams, when the line is granted (else the gateway polls).
        let stream_bits = (1u32 << (inputs as u32)) | if hda.has_input { 1 } else { 0 };
        hda.regs.write32(INTCTL, (1 << 31) | stream_bits);
        Some(hda)
    }

    // A controller given up on goes back into reset, so its command rings stop writing into the DMA region another
    // controller may take next (213-KRN-0127).
    fn halt(&mut self) {
        self.regs.write8(CORBCTL, 0); self.regs.write8(RIRBCTL, 0);
        self.regs.write32(GCTL, self.regs.read32(GCTL) & !1);
        for _ in 0..1000 { if self.regs.read32(GCTL) & 1 == 0 { break; } mind::time::sleep(1); }
    }

    pub fn summary(&self) -> &str { core::str::from_utf8(&self.summary[..self.summary_len]).unwrap_or("?") }

    fn dma(&mut self) -> &mut [u8] { self.ring.as_mut_slice() }

    fn start_corb(&mut self) {
        let r = &self.regs;
        r.write8(CORBCTL, 0); r.write8(RIRBCTL, 0);
        for _ in 0..100 { if r.read8(CORBCTL) & 2 == 0 && r.read8(RIRBCTL) & 2 == 0 { break; } mind::time::sleep(1); }
        // The largest ring each supports (size capability in bits 7:4: 256, 16 or 2 entries).
        let pick = |cap: u8| if cap & 0x40 != 0 { (2u8, 256) } else if cap & 0x20 != 0 { (1, 16) } else { (0, 2) };
        let (corb_code, corb_entries) = pick(r.read8(CORBSIZE));
        let (rirb_code, rirb_entries) = pick(r.read8(RIRBSIZE));
        r.write8(CORBSIZE, (r.read8(CORBSIZE) & !3) | corb_code); r.write8(RIRBSIZE, (r.read8(RIRBSIZE) & !3) | rirb_code);
        let (corb, rirb) = (self.physical + CORB_AT as u64, self.physical + RIRB_AT as u64);
        r.write32(CORBLBASE, corb as u32); r.write32(CORBUBASE, (corb >> 32) as u32);
        r.write32(RIRBLBASE, rirb as u32); r.write32(RIRBUBASE, (rirb >> 32) as u32);
        // Read pointer reset: set, seen set, cleared, seen clear (some controllers need both halves).
        r.write16(CORBRP, 0x8000);
        for _ in 0..100 { if r.read16(CORBRP) & 0x8000 != 0 { break; } mind::time::sleep(1); }
        r.write16(CORBRP, 0);
        for _ in 0..100 { if r.read16(CORBRP) & 0x8000 == 0 { break; } mind::time::sleep(1); }
        r.write16(CORBWP, 0);
        r.write16(RIRBWP, 0x8000);
        r.write16(RINTCNT, 1);
        // RINTCTL on: a controller stops taking verbs after RINTCNT responses until RIRBSTS's flag is cleared, and the
        // flag is only set with it (CIE stays off, so no interrupt reaches the line).
        r.write8(CORBCTL, 2); r.write8(RIRBCTL, 3);
        self.corb_entries = corb_entries; self.rirb_entries = rirb_entries; self.rirb_read = 0;
    }

    // One verb to the codec and its response, by polling the RIRB's write pointer.
    fn verb(&mut self, nid: u8, verb: u32, payload: u32) -> Option<u32> {
        let command = self.codec << 28 | (nid as u32) << 20 | if verb >= 0x100 { verb << 8 | (payload & 0xFF) } else { verb << 16 | (payload & 0xFFFF) };
        // A response that came after its verb gave up, or an unsolicited one, is no answer to this verb.
        let waiting = self.regs.read16(RIRBWP) as usize & 0xFF;
        if waiting != self.rirb_read { self.rirb_read = waiting; self.regs.write8(RIRBSTS, 0x5); }
        let write = ((self.regs.read16(CORBWP) as usize & 0xFF) + 1) % self.corb_entries;
        if write == self.regs.read16(CORBRP) as usize & 0xFF { return None; } // full: the controller reads no commands
        self.dma()[CORB_AT + write * 4..CORB_AT + write * 4 + 4].copy_from_slice(&command.to_le_bytes());
        self.regs.write16(CORBWP, write as u16);
        for spin in 0..300 {
            let wp = self.regs.read16(RIRBWP) as usize & 0xFF;
            if wp != self.rirb_read {
                self.rirb_read = (self.rirb_read + 1) % self.rirb_entries;
                let at = RIRB_AT + self.rirb_read * 8;
                let response = u32::from_le_bytes(self.ring.as_slice()[at..at + 4].try_into().unwrap());
                let extended = u32::from_le_bytes(self.ring.as_slice()[at + 4..at + 8].try_into().unwrap());
                self.regs.write8(RIRBSTS, 0x5);
                if extended & 0x10 != 0 { continue; } // an unsolicited response: not ours
                return Some(response);
            }
            if spin > 100 { mind::time::sleep(1); }
        }
        None
    }
    fn parameter(&mut self, nid: u8, id: u32) -> Option<u32> { self.verb(nid, 0xF00, id) }

    // Every widget of the audio function group, with its connections, pin capabilities and default configuration.
    fn widgets(&mut self, list: &mut [Widget; WIDGETS]) -> usize {
        let Some(groups) = self.parameter(0, 4) else { return 0 };
        let (first, count) = ((groups >> 16) & 0xFF, groups & 0xFF);
        let Some(afg) = (first..first + count).map(|n| n as u8).find(|&n| self.parameter(n, 5).is_some_and(|t| t & 0xFF == 1)) else { return 0 };
        let _ = self.verb(afg, 0x705, 0); // the function group at D0
        self.afg = afg;
        let nodes = self.parameter(afg, 4).unwrap_or(0);
        let (first, count) = ((nodes >> 16) & 0xFF, (nodes & 0xFF).min(WIDGETS as u32));
        let mut n = 0;
        for nid in first..first + count {
            let nid = nid as u8;
            let caps = self.parameter(nid, 9).unwrap_or(0);
            let mut w = Widget { nid, kind: ((caps >> 20) & 0xF) as u8, caps, ..Widget::default() };
            if w.kind == PIN { w.pin_caps = self.parameter(nid, 0xC).unwrap_or(0); w.config = self.verb(nid, 0xF1C, 0).unwrap_or(0); }
            if caps & (1 << 8) != 0 {
                let length = self.parameter(nid, 0xE).unwrap_or(0);
                let (long, total) = (length & 0x80 != 0, (length & 0x7F) as usize);
                let per = if long { 2 } else { 4 };
                let mut index = 0;
                while index < total && (w.count as usize) < codec::CONNECTIONS {
                    let entries = self.verb(nid, 0xF02, index as u32).unwrap_or(0);
                    for k in 0..per.min(total - index) {
                        let entry = if long { (entries >> (16 * k)) & 0xFFFF } else { (entries >> (8 * k)) & 0xFF };
                        let range = entry & if long { 0x8000 } else { 0x80 } != 0;
                        let id = (entry & if long { 0x7FFF } else { 0x7F }) as u8;
                        // A range entry lists every node from the previous one to this one.
                        if range && w.count > 0 { let mut from = w.connections[w.count as usize - 1] + 1; while from <= id && (w.count as usize) < codec::CONNECTIONS { w.connections[w.count as usize] = from; w.count += 1; from += 1; } }
                        else if (w.count as usize) < codec::CONNECTIONS { w.connections[w.count as usize] = id; w.count += 1; }
                    }
                    index += per;
                }
            }
            list[n] = w; n += 1;
        }
        n
    }

    // An amplifier's capabilities (0x12 output, 0xD input): the widget's own when it overrides them, else the function
    // group's.
    fn amp_caps(&mut self, w: &Widget, parameter: u32) -> u32 {
        let from = if w.caps & (1 << 3) != 0 { w.nid } else { self.afg };
        self.parameter(from, parameter).unwrap_or(0)
    }

    // The amplifier of `w` a level can set: its output one, or its input one on connection `index`; none if fixed.
    fn control(&mut self, w: &Widget, output: bool, index: u8) -> Option<Control> {
        if w.caps & if output { 1 << 2 } else { 1 << 1 } == 0 { return None; }
        let caps = self.amp_caps(w, if output { 0x12 } else { 0xD });
        levels::hda_amp(caps).map(|(amp, mute)| Control { nid: w.nid, output, index, amp, mute })
    }

    // Unmutes a node's output amplifier at 0 dB, and its input amplifier on connection `index`.
    fn unmute(&mut self, w: &Widget, index: u8) {
        let _ = self.verb(w.nid, 0x705, 0);
        if w.caps & (1 << 2) != 0 {
            let caps = self.amp_caps(w, 0x12);
            let _ = self.verb(w.nid, 0x3, 0xB000 | (caps & 0x7F));
        }
        if w.caps & (1 << 1) != 0 {
            let caps = self.amp_caps(w, 0xD);
            let _ = self.verb(w.nid, 0x3, 0x7000 | (index as u32) << 8 | (caps & 0x7F));
        }
        if w.count > 1 && w.kind != MIXER { let _ = self.verb(w.nid, 0x701, index as u32); }
    }

    // Apple's Cirrus codecs (CS4206, CS4207) power the speaker and headphone amplifiers by GPIOs of the function group,
    // as codec::apple_amplifiers keeps them by machine; the ones found, None elsewhere.
    fn apple_amplifiers(&mut self, headphone: bool) -> Option<codec::Amplifiers> {
        let vendor = self.parameter(0, 0).unwrap_or(0);
        let ssid = self.verb(self.afg, 0xF20, 0).unwrap_or(0); // the subsystem ID: the machine
        let a = codec::apple_amplifiers(vendor, ssid)?;
        let gpios = self.parameter(self.afg, 0x11).unwrap_or(0) & 0xFF;
        let data = if headphone { a.headphones } else { a.speakers };
        let _ = self.verb(self.afg, 0x716, a.speakers | a.headphones); // mask
        let _ = self.verb(self.afg, 0x717, a.speakers | a.headphones); // direction: outputs
        let _ = self.verb(self.afg, 0x715, data);
        let read = self.verb(self.afg, 0xF15, 0).unwrap_or(0xFF);
        mind::println!("[AUDIO] HDA: APPLE {:08X}, CIRRUS AMPLIFIERS: GPIO {:#04X} OF {} SET, READ {:#04X}", ssid, data, gpios, read);
        Some(a)
    }

    // Cirrus's CS4206/4207 take a digital microphone on pins 0xE (DMIC1) and 0x12 (DMIC2), switched on by a bit of
    // coefficient 4 of the vendor widget (codec::cirrus_digital_microphone): the MacBook Pro's internal microphone.
    fn cirrus_digital_microphone(&mut self, pin: u8) {
        let vendor = self.parameter(0, 0).unwrap_or(0);
        let Some(bit) = codec::cirrus_digital_microphone(vendor, pin) else { return };
        let v = codec::CIRRUS_VENDOR;
        let _ = self.verb(v, 0x703, 1); // the vendor widget's processing on
        let _ = self.verb(v, 0x5, 4); // coefficient index 4
        let before = self.verb(v, 0xC00, 0).unwrap_or(0) & 0xFFFF;
        let _ = self.verb(v, 0x5, 4);
        let _ = self.verb(v, 0x4, before | bit as u32);
        let _ = self.verb(v, 0x5, 4);
        let after = self.verb(v, 0xC00, 0).unwrap_or(0) & 0xFFFF;
        mind::println!("[AUDIO] HDA: CIRRUS DIGITAL MICROPHONE ON PIN {:#X}: COEFFICIENT 4 {:#06X} -> {:#06X}", pin, before, after);
    }

    // A chain from an output pin to its DAC unmuted at 0 dB, the DAC on the output stream; the DAC and the volume's
    // amplifier, the output one nearest the DAC that has settings.
    fn feed(&mut self, list: &[Widget], path: &[(u8, u8)]) -> (u8, Option<Control>) {
        for &(nid, index) in path { let w = node(list, nid); self.unmute(&w, index); }
        let dac = path[path.len() - 1].0;
        let _ = self.verb(dac, 0x706, OUT_TAG << 4);
        let _ = self.verb(dac, 0x2, FORMAT as u32);
        (dac, path.iter().rev().find_map(|&(nid, _)| self.control(&node(list, nid), true, 0)))
    }

    // An amplifier that follows the volume beside the output's own, unless it is that one or follows already.
    fn follow(&mut self, amp: Option<Control>) {
        let Some(c) = amp else { return };
        if self.out_amp.is_some_and(|o| o.nid == c.nid) || self.followers.iter().flatten().any(|f| f.nid == c.nid) { return; }
        if let Some(slot) = self.followers.iter_mut().find(|f| f.is_none()) { *slot = Some(c); }
    }

    // Chooses and sets up the output and input paths (codec::output, codec::input); false without an output.
    fn configure(&mut self, summary: &mut [u8; SUMMARY], len: &mut usize) -> bool {
        let mut list = [Widget::default(); WIDGETS];
        let n = self.widgets(&mut list);
        let list = &list[..n];
        let Some((pin, path, depth)) = codec::output(list) else { return false };
        let (dac, amp) = self.feed(list, &path[..depth]);
        self.out_amp = amp;
        let headphone = pin.device() == HEADPHONE;
        let _ = self.verb(pin.nid, 0x707, 0x40 | if headphone { 0x80 } else { 0 });
        if pin.pin_caps & codec::EAPD != 0 { let _ = self.verb(pin.nid, 0x70C, 2); } // EAPD: the external amplifier on
        put(summary, len, format_args!("; OUT PIN {:#X} ({}) <- DAC {:#X}", pin.nid, ["LINE", "SPEAKER", "HEADPHONE"].get(pin.device() as usize).unwrap_or(&"?"), dac));
        let amplifiers = self.apple_amplifiers(headphone);
        // The other speaker pins of its association, where the build drives them, play the same stream from their DACs,
        // their volume following (the MacBook Pro's 0xB beside 0xA).
        let (mut speakers, mut count) = ([pin; codec::SPEAKERS], 1);
        let (others, n) = codec::companions(list, &pin);
        for &(other, path, depth) in &others[..n] {
            if !COMPANIONS {
                mind::println!("[AUDIO] HDA: SPEAKER PIN {:#X} OF PIN {:#X}'S ASSOCIATION {} LEFT OFF (A BUILD WITH MIND_AUDIO_COMPANIONS DRIVES IT)", other.nid, pin.nid, pin.association());
                continue;
            }
            let (other_dac, amp) = self.feed(list, &path[..depth]);
            self.follow(amp);
            let _ = self.verb(other.nid, 0x707, 0x40);
            if other.pin_caps & codec::EAPD != 0 { let _ = self.verb(other.nid, 0x70C, 2); }
            mind::println!("[AUDIO] HDA: SPEAKER PIN {:#X} <- DAC {:#X} TOO, OF PIN {:#X}'S ASSOCIATION {}", other.nid, other_dac, pin.nid, pin.association());
            speakers[count] = other; count += 1;
        }
        // A headphone jack beside the speakers (551-DRV-0056): its path fed the same stream, its volume following;
        // watched from here on.
        if let Some((jack, path, depth)) = codec::jack_path(list, pin.nid) {
            let (jack_dac, amp) = self.feed(list, &path[..depth]);
            self.follow(amp);
            self.jack = Some(codec::Jack { pin: jack, dac: jack_dac, speakers, count, afg: self.afg, amplifiers, headphones: None });
        }
        match codec::input(list) {
            Some((pin, path, depth)) if self.has_input => {
                for &(nid, index) in &path[..depth] { let w = node(list, nid); self.unmute(&w, index); }
                // The gain: the input amplifier nearest the ADC that has settings, the pin's apart; the pin's own one
                // is the boost where it raises the level, else the gain.
                for &(nid, index) in &path[..depth - 1] {
                    if let Some(c) = self.control(&node(list, nid), false, index) { self.in_amp = Some(c); break; }
                }
                if let Some(c) = self.control(&pin, false, 0) {
                    if self.in_amp.is_some() && c.amp.zero + 1 < c.amp.steps { self.boost_amp = Some(c); } else if self.in_amp.is_none() { self.in_amp = Some(c); }
                }
                let adc = path[0].0;
                let _ = self.verb(adc, 0x706, IN_TAG << 4);
                let _ = self.verb(adc, 0x2, FORMAT as u32);
                // A microphone gets its bias voltage (80 % where the pin offers it).
                let vref = if pin.device() == MICROPHONE && pin.pin_caps & (1 << 12) != 0 { 4 } else { 0 };
                let _ = self.verb(pin.nid, 0x707, 0x20 | vref);
                self.cirrus_digital_microphone(pin.nid);
                put(summary, len, format_args!("; IN PIN {:#X} ({}) -> ADC {:#X}", pin.nid, if pin.device() == MICROPHONE { "MICROPHONE" } else { "LINE" }, adc));
            }
            _ => { self.has_input = false; put(summary, len, format_args!("; NO INPUT PATH")); }
        }
        self.watch_jack();
        let mut sent = 0;
        self.dump(list, &mut sent);
        let codecs = self.regs.read16(STATESTS);
        self.dump_others(codecs, &mut sent);
        true
    }

    /// Whether a headphone jack is watched.
    pub fn watches(&self) -> bool { self.jack.is_some() }

    /// Looks at the headphone jack (551-DRV-0056): at the first look and on each change, the speaker's pin and
    /// amplifier off while headphones are in and on again when they are out; logged once per change.
    pub fn watch_jack(&mut self) {
        let Some(mut jack) = self.jack else { return };
        if let Some((r, sense)) = jack.watch(self) {
            let (mut pins, mut gpio) = (mind::util::FixedBuf::<24>::new(), mind::util::FixedBuf::<16>::new());
            for (i, s) in jack.speakers().iter().enumerate() { let _ = core::fmt::Write::write_fmt(&mut pins, format_args!("{}{:#X}", if i > 0 { " " } else { "" }, s.nid)); }
            if let Some(g) = r.gpio { let _ = core::fmt::Write::write_fmt(&mut gpio, format_args!(", GPIO {:#04X}", g)); }
            if r.jack != 0 {
                mind::println!("[AUDIO] HEADPHONES IN (PIN {:#X}, SENSE {:08X}): THEY PLAY FROM DAC {:#X} (CONTROL {:#04X}); THE SPEAKER PINS {} OFF{}", jack.pin.nid, sense, jack.dac, r.jack, pins.as_str(), gpio.as_str());
            } else {
                mind::println!("[AUDIO] HEADPHONES OUT (PIN {:#X}, SENSE {:08X}): THE SPEAKER PINS {} PLAY (CONTROL {:#04X}); THE JACK'S PIN OFF{}", jack.pin.nid, sense, pins.as_str(), r.speaker, gpio.as_str());
            }
        }
        self.jack = Some(jack);
    }

    // The codec's every widget to the log once (551-DRV-0056), as now set: what it is, a pin's configuration and
    // capabilities, the connections and amplifiers; a Cirrus codec's vendor coefficients too. `sent` counts the lines.
    fn dump(&mut self, list: &[Widget], sent: &mut usize) {
        let mut sink = |line: &str| {
            if *sent > 0 && *sent % DUMP_RATE == 0 { mind::time::sleep(1020 - mind::time::uptime_ms() % 1000); }
            mind::println!("{}", line);
            *sent += 1;
        };
        let (afg, address) = (self.afg, self.codec);
        let mut q = |id: u32| self.parameter(afg, id).unwrap_or(0);
        let mut g = codec::Group { address, nid: afg, nodes: q(4), caps: q(8), pcm: q(0xA), formats: q(0xB), amp_in: q(0xD), amp_out: q(0x12),
                                   power: q(0xF), gpio: q(0x11), ..codec::Group::default() };
        g.vendor = self.parameter(0, 0).unwrap_or(0);
        g.revision = self.parameter(0, 2).unwrap_or(0);
        g.subsystem = self.verb(afg, 0xF20, 0).unwrap_or(0);
        g.gpio_data = self.verb(afg, 0xF15, 0).unwrap_or(0);
        g.gpio_mask = self.verb(afg, 0xF16, 0).unwrap_or(0);
        g.gpio_direction = self.verb(afg, 0xF17, 0).unwrap_or(0);
        codec::dump_group(&g, &mut sink);
        for w in list {
            let mut s = codec::State::default();
            if w.count > 1 && w.kind != MIXER { s.selected = self.verb(w.nid, 0xF01, 0).unwrap_or(0) as u8; }
            if w.caps & (1 << 1) != 0 {
                s.amp_in = self.amp_caps(w, 0xD);
                let inputs = if w.kind == MIXER { (w.count as usize).clamp(1, 4) } else { 1 };
                for i in 0..inputs {
                    let index = if w.kind == MIXER { i as u32 } else { s.selected as u32 };
                    s.gains_in[i] = self.verb(w.nid, 0xB, 0x2000 | index).unwrap_or(0) as u8;
                }
            }
            if w.caps & (1 << 2) != 0 { s.amp_out = self.amp_caps(w, 0x12); s.gain_out = self.verb(w.nid, 0xB, 0xA000).unwrap_or(0) as u8; }
            if w.kind == PIN {
                s.control = self.verb(w.nid, 0xF07, 0).unwrap_or(0) as u8;
                if w.pin_caps & codec::EAPD != 0 { s.eapd = self.verb(w.nid, 0xF0C, 0).unwrap_or(0) as u8; }
                if w.pin_caps & codec::PRESENCE != 0 { s.sense = codec::sense(self, w); }
            }
            codec::dump_widget(self.codec, w, &s, &mut sink);
            if w.kind == VENDOR && g.vendor >> 16 == 0x1013 {
                let mut coefficients = [0u16; 32];
                for (i, c) in coefficients.iter_mut().enumerate() { let _ = self.verb(w.nid, 0x5, i as u32); *c = self.verb(w.nid, 0xC00, 0).unwrap_or(0) as u16; }
                codec::dump_coefficients(self.codec, w.nid, &coefficients, &mut sink);
            }
        }
    }

    // The other codecs on the link to the log too (551-DRV-0056); the gateway drives the first.
    fn dump_others(&mut self, codecs: u16, sent: &mut usize) {
        let (driven, afg) = (self.codec, self.afg);
        for address in (0..15).filter(|&a| a != driven && codecs & (1 << a) != 0) {
            self.codec = address;
            let mut list = [Widget::default(); WIDGETS];
            let n = self.widgets(&mut list);
            if n == 0 { mind::println!("[AUDIO] CODEC {}: NO AUDIO FUNCTION GROUP", address); continue; }
            self.dump(&list[..n], sent);
        }
        (self.codec, self.afg) = (driven, afg);
    }

    // A stream descriptor reset and set to a cyclic list of `count` buffers from DMA offset `at`.
    fn program(&mut self, sd: usize, list: usize, count: usize, tag: u32, at: usize) {
        let r = &self.regs;
        r.write8(sd + SD_CTL, 0);
        r.write8(sd + SD_CTL, 1);
        for _ in 0..100 { if r.read8(sd + SD_CTL) & 1 != 0 { break; } mind::time::sleep(1); }
        r.write8(sd + SD_CTL, 0);
        for _ in 0..100 { if r.read8(sd + SD_CTL) & 1 == 0 { break; } mind::time::sleep(1); }
        for i in 0..count {
            let address = self.physical + (at + i * BUFFER_BYTES) as u64;
            let entry = &mut self.ring.as_mut_slice()[list + i * 16..list + i * 16 + 16];
            entry[..8].copy_from_slice(&address.to_le_bytes());
            entry[8..12].copy_from_slice(&(BUFFER_BYTES as u32).to_le_bytes());
            entry[12..16].copy_from_slice(&1u32.to_le_bytes()); // interrupt on completion
        }
        let base = self.physical + list as u64;
        let r = &self.regs;
        r.write32(sd + SD_BDPL, base as u32); r.write32(sd + SD_BDPU, (base >> 32) as u32);
        r.write32(sd + SD_CBL, (count * BUFFER_BYTES) as u32);
        r.write16(sd + SD_LVI, (count - 1) as u16);
        r.write16(sd + SD_FMT, FORMAT);
        r.write8(sd + SD_CTL + 2, (tag << 4) as u8);
    }
    fn run(&self, sd: usize, on: bool) { self.regs.write8(sd + SD_CTL, if on { 0x1E } else { 0 }); } // RUN with IOCE, FEIE, DEIE

    // Playback position: buffers played since the last look are cleared, so a ring the writer left plays silence.
    // Capture: the completed buffers are kept for the reader.
    pub fn update(&mut self) {
        if self.started {
            let now = self.regs.read32(self.out_sd + SD_LPIB) as usize / BUFFER_BYTES % BUFFERS;
            let before = self.queued;
            while self.played != now {
                let at = self.played * BUFFER_BYTES;
                self.dma()[at..at + BUFFER_BYTES].fill(0);
                self.queued = self.queued.saturating_sub(1);
                self.tail.played(self.played);
                self.played = (self.played + 1) % BUFFERS;
            }
            if self.queued == 0 { self.head = (now + 1) % BUFFERS; }
            if let Some(told) = self.dry.played(mind::time::uptime_ms() as u64, before - self.queued, self.queued) {
                mind::println!("[AUDIO] HDA: PLAYED {} MS, THE RING RAN DRY {} TIMES (THE LONGEST {} MS)", told.buffers as usize * BUFFER_BYTES / (mind::abi::AUDIO_RATE * 4 / 1000), told.gaps, told.longest_ms);
            }
        }
        if self.capture {
            let now = self.regs.read32(self.in_sd + SD_LPIB) as usize / BUFFER_BYTES % CAPTURE_BUFFERS;
            let ring = &self.ring.as_slice()[CAPTURE_AT..CAPTURE_AT + CAPTURE_BUFFERS * BUFFER_BYTES];
            self.follower.follow(ring, now, mind::time::uptime_ms() as u64, CAPTURE_MS, &mut self.kept);
        }
    }

    pub fn free(&mut self) -> usize { self.update(); BUFFERS - 2 - self.queued }
    pub fn active(&self) -> bool { self.started || self.capture }

    fn submit(&mut self, fill: impl FnOnce(&mut [u8]) -> usize) {
        let at = self.head * BUFFER_BYTES;
        let bytes = fill(&mut self.ring.as_mut_slice()[at..at + BUFFER_BYTES]);
        let factor = self.out_factor;
        levels::scale_bytes(&mut self.ring.as_mut_slice()[at..at + bytes], factor);
        self.dma()[at + bytes..at + BUFFER_BYTES].fill(0);
        self.dry.queued(mind::time::uptime_ms() as u64);
        self.tail.queued(self.head, bytes);
        self.head = (self.head + 1) % BUFFERS; self.queued += 1;
        if !self.started { self.played = 0; self.run(self.out_sd, true); self.started = true; }
    }
    pub fn play(&mut self, pcm: &[u8]) -> usize {
        let mut done = 0;
        while done + 4 <= pcm.len() {
            let free = self.free();
            // A short piece goes on where the one before it ended.
            let at = self.regs.read32(self.out_sd + SD_LPIB) as usize;
            if let Some(place) = self.tail.take(BUFFERS, at, (pcm.len() - done) & !3) {
                let (take, factor) = (place.len(), self.out_factor);
                let into = &mut self.ring.as_mut_slice()[place];
                into.copy_from_slice(&pcm[done..done + take]);
                levels::scale_bytes(into, factor);
                done += take;
                continue;
            }
            if free == 0 { break; }
            let take = (pcm.len() - done).min(BUFFER_BYTES) & !3;
            self.submit(|buffer| { buffer[..take].copy_from_slice(&pcm[done..done + take]); take });
            done += take;
        }
        done
    }
    pub fn tone(&mut self, hz: usize, ms: usize, sine: fn(u32) -> i16) -> usize {
        let frames = mind::abi::AUDIO_RATE * ms.min(5000) / 1000; let mut phase: u32 = 0; let step = (hz.clamp(20, 20_000) as u32) * 64 * 256 / mind::abi::AUDIO_RATE as u32;
        let mut done = 0;
        while done < frames && self.free() > 0 {
            let take = (frames - done).min(BUFFER_BYTES / 4);
            self.submit(|buffer| {
                for frame in buffer[..take * 4].chunks_exact_mut(4) {
                    let sample = sine(phase / 256).to_le_bytes(); phase = phase.wrapping_add(step);
                    frame[..2].copy_from_slice(&sample); frame[2..].copy_from_slice(&sample);
                }
                take * 4
            });
            done += take;
        }
        done
    }
    pub fn reset(&mut self) {
        self.run(self.out_sd, false);
        self.dma()[..CAPTURE_AT].fill(0);
        self.program(self.out_sd, OUT_LIST, BUFFERS, OUT_TAG, 0);
        self.head = 0; self.queued = 0; self.played = 0; self.started = false; self.tail = Tail::default(); self.dry = Dry::default();
    }
    pub fn record_start(&mut self) -> bool {
        if !self.has_input { return false; }
        if self.capture { return true; }
        self.program(self.in_sd, IN_LIST, CAPTURE_BUFFERS, IN_TAG, CAPTURE_AT);
        let now = mind::time::uptime_ms() as u64;
        self.kept.start(now);
        self.follower.start(now);
        self.run(self.in_sd, true);
        self.capture = true;
        true
    }
    pub fn record_stop(&mut self) { self.run(self.in_sd, false); self.capture = false; self.kept.clear(); }
    pub fn record_read(&mut self, out: &mut [u8]) -> (usize, bool) {
        self.update();
        let (bytes, lost) = self.kept.read(out, mind::time::uptime_ms() as u64);
        levels::scale_bytes(&mut out[..bytes], self.in_factor);
        (bytes, lost)
    }

    /// Sets an amplifier a level controls.
    pub fn set_amp(&mut self, c: Control, setting: u8, mute: bool) { let _ = self.verb(c.nid, 0x3, levels::hda_gain(c.output, c.index, setting, mute && c.mute)); }
    // Clears the streams' status flags and the controller's.
    pub fn clear_status(&mut self) {
        for sd in [self.out_sd, self.in_sd] { let status = self.regs.read8(sd + SD_STS); if status != 0 { self.regs.write8(sd + SD_STS, status); } }
        let _ = self.regs.read32(INTSTS);
        self.update();
    }
    pub fn interrupt(&mut self) { self.clear_status(); self.interrupts += 1; }
}

impl codec::Verbs for Hda {
    fn verb(&mut self, nid: u8, verb: u32, payload: u32) -> Option<u32> { Hda::verb(self, nid, verb, payload) }
    fn pause(&mut self, ms: usize) { mind::time::sleep(ms); }
}
