#![no_std]
#![no_main]
// Ring 3 driver of the Allwinner CIR receiver (100004-DRV-0124): the H5's R_CIR-RX behind PL11, where the Orange Pi
// Zero's expansion board puts its IR receiver. Its registers in SLOT_DEV0 (the node's page), polled: no interrupt is
// bound. Frames of NEC, RC-5 and RC-6 remotes become key presses for the focused task through the input privilege in
// SLOT_PRIV, as a keyboard's do, volume up, volume down and mute among them (ABI 44); data/input/ir.conf (the read-only
// scope in SLOT_INPUT_SETTINGS) maps a remote's codes, and a code with no key is logged once, in that file's form, with
// its address and command. Its clocks, reset and pin are init's to open.
// Arguments: the node's compatible string and `clock=` (the R_PRCM's IR clock register as init left it, hex).
use mind::abi;
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, CAP_KIND_INPUT, CAP_KIND_MMIO, SLOT_DEV0, SLOT_INPUT_SETTINGS, SLOT_PRIV};
use mind::dev::{cap_info, Mmio};
use mind::idl::{vfs, wire};
use mind::ipc::Endpoint;
use mind::keys::{self, Ps2};

mod cir;
mod decode;
mod keymap;
mod receiver;

use cir::{Cir, Fault, Timing};
use decode::{Decoded, Frame, Level};
use keymap::{Keymap, Out, Presses, Said};
use receiver::{Event, Receiver};

const TAG: &str = "[SUNXI_IR]";
const POLL_MS: usize = 10; // the FIFO holds 64 bytes, some 40 ms of a remote's densest frame
const READ_EVERY_MS: u64 = 2000; // data/input/ir.conf looked at again this often, between frames
const READ_MS: u32 = 500;
const FRAMES_SHOWN: u32 = 16; // undecoded frames logged with their levels, then each 64th

struct Regs(Mmio);
impl cir::Bus for Regs {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
    fn pop(&mut self) -> u8 { self.0.read8(cir::RXFIFO) }
}

// The arguments init passes: the compatible string and the IR clock register.
fn args(text: &str) -> (&str, Option<u32>) {
    let (mut compatible, mut clock) = ("", None);
    for word in text.split_whitespace() {
        if let Some(value) = word.strip_prefix("clock=") { clock = u32::from_str_radix(value.trim_start_matches("0x"), 16).ok(); }
        else if word.contains(',') { compatible = word; }
    }
    (compatible, clock)
}

// The sample timing from init's clock register, else the rate this block is normally given, said as assumed.
fn timing(clock: Option<u32>) -> Option<(Timing, &'static str)> {
    match clock {
        Some(register) => {
            let Some(hz) = cir::module_clock_hz(register) else { mind::println!("{} THE IR CLOCK REGISTER IS {:#010x}: GATED OR FROM AN UNKNOWN SOURCE: NOT DRIVEN", TAG, register); return None };
            let Some(timing) = Timing::for_clock(hz) else { mind::println!("{} THE IR CLOCK IS {} HZ: NO SAMPLE CLOCK OF IT IS FINE ENOUGH FOR A REMOTE: NOT DRIVEN", TAG, hz); return None };
            Some((timing, "FROM ITS ARGUMENT"))
        }
        None => Timing::for_clock(cir::DEFAULT_CLOCK_HZ).map(|t| (t, "ASSUMED: NO ARGUMENT")),
    }
}

// The levels of a frame no protocol took: how many, and the first ones, for a remote of another protocol.
struct Levels<'a>(&'a [Level]);
impl core::fmt::Display for Levels<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        write!(f, "{} LEVELS", self.0.len())?;
        for level in self.0.iter().take(12) { write!(f, " {}{}", if level.mark { '+' } else { '-' }, level.us)?; }
        f.write_str(if self.0.len() > 12 { " ... US" } else { " US" })
    }
}

// What data/input/ir.conf held when last looked at.
enum Look { NoScope, Missing, Text(usize), Failed }

fn look(buffer: &mut [u8]) -> Look {
    if cap_info(SLOT_INPUT_SETTINGS).0 != CAP_KIND_ENDPOINT { return Look::NoScope; }
    let scope = Endpoint(SLOT_INPUT_SETTINGS);
    wire::with_timeout(READ_MS, || {
        let Ok(Ok(root)) = vfs::root(scope, "") else { return Look::Failed };
        let read = match vfs::open(scope, root, keymap::FILE, 0) {
            Ok(Ok(file)) => { let got = vfs::read(scope, file, 0, buffer.len() as u32, buffer); let _ = vfs::close(scope, file); match got { Ok(Ok(n)) => Look::Text(n), _ => Look::Failed } }
            Ok(Err(vfs::Error::NotFound)) => Look::Missing,
            _ => Look::Failed,
        };
        let _ = vfs::close(scope, root);
        read
    })
}

// FNV-1a of what was read, so an unchanged file is not read into the map again.
fn digest(bytes: &[u8]) -> u64 { bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)) }

// Key presses go on only with the input privilege; none is logged (a remote's digits may be a code), only a code with
// no key, once, so that the owner can map it, and the first of each volume key sent, for the board's check.
struct Driver { keymap: Keymap, presses: Presses, unmapped: Said, decoder: Ps2, input: bool, volume_said: u8, undecoded: u32, overruns: u32, too_long: u32 }

impl Driver {
    // One decoded frame at `now`.
    fn decoded(&mut self, decoded: Decoded, now: u64) {
        match self.keymap.out(&mut self.presses, decoded, now) {
            None => {}
            Some(Out::Unmapped(code)) => if self.unmapped.first(code.protocol, code.scancode) {
                let (name, scancode, (address, command)) = (code.protocol.name(), code.scancode, code.protocol.parts(code.scancode));
                mind::println!("{} NO KEY FOR {} {:#06x} (ADDRESS {:#04x}, COMMAND {:#04x}): A LINE \"{} {:#06x} <key>\" IN data/input/ir.conf GIVES IT ONE",
                               TAG, name, scancode, address, command, name, scancode);
            },
            Some(_) if !self.input => {}
            // Volume and mute: a press of their own key code (ABI 44).
            Some(Out::Code(code)) => {
                mind::keyboard::deliver("SUNXI_IR", &self.decoder, keys::Event::Key(keymap::press(code, self.decoder.mods())));
                let bit = 1u8 << (code - abi::KEY_VOLUME_UP).min(7);
                if self.volume_said & bit == 0 {
                    self.volume_said |= bit;
                    let name = match code { abi::KEY_VOLUME_UP => "VOLUME UP", abi::KEY_VOLUME_DOWN => "VOLUME DOWN", _ => "MUTE" };
                    mind::println!("{} {} SENT AS KEY CODE {} (THE FIRST; THE NEXT NOT LOGGED)", TAG, name, code);
                }
            }
            // A press and its release, as a keyboard sends them; the decoder gives the press its event word.
            Some(Out::Scan { extended, make }) => for byte in [make, make | 0x80] {
                if extended { let _ = self.decoder.feed(0xE0); }
                if let Some(event) = self.decoder.feed(byte) { mind::keyboard::deliver("SUNXI_IR", &self.decoder, event); }
            },
        }
    }

    fn frame(&mut self, frame: Frame, now: u64) {
        match frame {
            Frame::Levels(levels) => match decode::decode(levels) {
                Some(decoded) => self.decoded(decoded, now),
                None => {
                    self.undecoded += 1;
                    if self.undecoded <= FRAMES_SHOWN || self.undecoded % 64 == 0 { mind::println!("{} A FRAME OF NO PROTOCOL IT DECODES ({} SO FAR): {}", TAG, self.undecoded, Levels(levels)); }
                }
            },
            Frame::TooLong(count) => {
                self.too_long += 1;
                if self.too_long <= FRAMES_SHOWN || self.too_long % 64 == 0 { mind::println!("{} A FRAME OF {} LEVELS, LONGER THAN ANY IT DECODES: DROPPED ({} SO FAR)", TAG, count, self.too_long); }
            }
        }
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("sunxi_ir — driver of the Allwinner CIR receiver (the H5's IR receiver on PL11): NEC, RC-5 and RC-6 remotes' keys to the focused program.\nUsage: started by init with the node's compatible string and clock=; keys of a remote in data/input/ir.conf, lines \"<protocol> <scancode> <key>\".");
    let (compatible, clock) = args(mind::process::args_str());
    if !cir::CIR.contains(&compatible) {
        mind::println!("{} {} IS NO CIR RECEIVER THIS DRIVER SERVES: NOT DRIVEN", TAG, if compatible.is_empty() { "NO COMPATIBLE STRING" } else { compatible });
        return;
    }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { mind::println!("{} NO REGISTERS IN SLOT_DEV0", TAG); return; }
    let Ok(registers) = Mmio::map(SLOT_DEV0) else { mind::println!("{} ITS REGISTERS NOT MAPPED", TAG); return };
    if registers.len() < cir::SPAN { mind::println!("{} ITS REGISTERS ARE {} BYTES, FEWER THAN THE {} IT USES", TAG, registers.len(), cir::SPAN); return; }
    let Some((timing, whence)) = timing(clock) else { return };
    let cir = match Cir::start(Regs(registers), timing) {
        Ok(cir) => cir,
        Err(Fault::Unclocked) => { mind::println!("{} ITS REGISTERS READ AS ZERO: ITS BUS CLOCK IS GATED OR ITS RESET HELD (THE R_PRCM'S, INIT'S TO OPEN)", TAG); return }
        Err(Fault::Readback { wrote, read }) => { mind::println!("{} CIR_CONFIG READ BACK {:#010x}, NOT THE {:#010x} WRITTEN: NOT DRIVEN", TAG, read, wrote); return }
    };
    let input = cap_info(SLOT_PRIV).0 == CAP_KIND_INPUT;
    mind::println!("{} {}: RECEIVING; IR CLOCK {} HZ ({}), A SAMPLE EACH {} NS, A PACKET ENDS AFTER {} US; POLLED EVERY {} MS; NEC, RC-5 AND RC-6{}",
        TAG, compatible, timing.clock_hz, whence, timing.sample_ns(), timing.idle_us(), POLL_MS,
        if input { "" } else { "; NO INPUT PRIVILEGE: CODES ARE LOGGED, NO KEY GOES ON" });
    let mut receiver = Receiver::new(cir);
    let mut driver = Driver { keymap: Keymap::new(), presses: Presses::new(), unmapped: Said::new(), decoder: Ps2::new(), input, volume_said: 0, undecoded: 0, overruns: 0, too_long: 0 };
    let mut text = [0u8; keymap::FILE_MAX];
    let (mut last, mut next_look, mut said_scope) = (None, 0u64, false);
    loop {
        mind::time::sleep(POLL_MS);
        let now = mind::time::uptime_ms() as u64;
        receiver.poll(now, &mut |event| match event {
            Event::Frame(frame) => driver.frame(frame, now),
            Event::Overrun => {
                driver.overruns += 1;
                if driver.overruns.is_power_of_two() { mind::println!("{} ITS FIFO OVERRAN: A FRAME LOST ({} SO FAR)", TAG, driver.overruns); }
            }
        });
        if now < next_look || !receiver.quiet(now) { continue; }
        next_look = now + READ_EVERY_MS;
        match look(&mut text) {
            Look::Text(n) if last != Some(digest(&text[..n])) => {
                last = Some(digest(&text[..n]));
                let read = driver.keymap.read(&text[..n]);
                driver.unmapped.clear();
                let mut also = mind::util::FixedBuf::<80>::new();
                if read.bad > 0 { let _ = core::fmt::Write::write_fmt(&mut also, format_args!(", {} LINES NOT READ (THE FIRST: LINE {})", read.bad, read.first_bad)); }
                if read.over > 0 { let _ = core::fmt::Write::write_fmt(&mut also, format_args!(", {} PAST THE {} KEPT", read.over, keymap::ENTRIES)); }
                mind::println!("{} data/input/ir.conf READ: {} KEYS{}", TAG, read.keys, also.as_str());
            }
            Look::Missing if last != Some(0) => { last = Some(0); let _ = driver.keymap.read(b""); mind::println!("{} NO data/input/ir.conf: THE RC-5 TV AND MCE REMOTES' OWN CODES ONLY", TAG); }
            Look::NoScope if !said_scope => { said_scope = true; mind::println!("{} data/input/ir.conf NOT READ: NO SCOPE OF data/input/; THE RC-5 TV AND MCE REMOTES' OWN CODES ONLY", TAG); }
            _ => {}
        }
    }
}
