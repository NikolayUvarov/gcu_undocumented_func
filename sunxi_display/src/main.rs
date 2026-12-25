#![no_std]
#![no_main]
// Ring 3 driver of the Allwinner H616's HDMI output (100004-DRV-0122): the Orange Pi Zero 3's micro-HDMI, through the
// display engine 3.3's mixer 0, TCON TOP, TCON TV 0 and the DesignWare HDMI TX with its PHY. Polled: no interrupt is
// bound. It reads the monitor's hot-plug line and EDID over the HDMI's DDC master, picks a mode at the pixel clock init
// made (mode.rs), lights it scanning the DMA region in SLOT_MEM, offers that region to the compositor when init granted
// a client of it, and follows the hot-plug line. The CCU's clocks, gates and resets and the syscon's SRAM C are init's
// to open (ccu.rs, the request in 100004-DRV-0122). Slots: SLOT_DEV0 the DE (4 MiB at 0x01000000), SLOT_DEV1 the HDMI
// controller, SLOT_IRQ the HDMI PHY's glue, SLOT_MEM the region (below 4 GiB, uncached where DMA is not coherent,
// 100004-KRN-0304), 7 TCON TOP, 8 TCON TV 0, SLOT_DISPLAY a client of the compositor badged BADGE_SCREEN (optional).
// Arguments: the node's compatible string, `clock=` (the pixel clock in kHz init's CCU writes made), `screen=WxH` (the
// region is a screen of that size: the mode must match it) and `pattern` (colour bars drawn into the region first).
// On the H5 (100004-DRV-0125, the mixer node's compatible string) it changes no mode: it takes U-Boot's scan-out as it is
// and flips the layer between the GOP's framebuffer and the buffers of its region at vertical blank (flip.rs), each
// buffer the compositor drew a frame into (display.wit 1.6, frames.rs). Slots there: SLOT_DEV0 DE2's RT-mixer 0,
// SLOT_DEV1 the TCON TV (only read), SLOT_MEM the region of back buffers, SLOT_DISPLAY a client of the compositor badged
// BADGE_FLIP. Arguments: `fb=` (the GOP framebuffer's physical address) and `test` (flips between it and colour bars
// first, for the board's check).
use mind::abi::{BootInfo, CAP_KIND_DMA, CAP_KIND_ENDPOINT, CAP_KIND_MMIO, PIXEL_BGR, SLOT_DEV0, SLOT_DEV1, SLOT_DISPLAY, SLOT_IRQ, SLOT_MEM};
use mind::dev::{cap_info, Dma, Mmio};
use mind::idl::display::{self as wit, PixelFormat};
use mind::ipc::Endpoint;

#[allow(dead_code)]
mod a733;
mod ccu;
mod de2;
mod de33;
#[allow(dead_code)]
#[path = "../../display/src/edid.rs"]
mod edid;
mod flip;
mod frames;
mod hdmi;
mod mode;
mod pipeline;
mod soc;
mod tcon;
#[allow(dead_code)]
#[path = "../../display/src/timing.rs"]
mod timing;

use soc::Block;

const TAG: &str = "[SUNXI_DISPLAY]";
/// The HDMI outputs driven, by the controller node's first compatible string: the H616's (and the H618's, T507's, H700's).
const COMPATIBLE: [&str; 1] = ["allwinner,sun50i-h616-dw-hdmi"];
/// The H5's DE2 mixer 0 (its tree has the H3's compatible string): the page flip on U-Boot's mode.
const FLIP_COMPATIBLE: &str = "allwinner,sun8i-h3-de2-mixer-0";
/// The A733's HDMI output (205-DRV-0142): the firmware's mode read back, re-timed to `mode=` where init passes one.
const A733_COMPATIBLE: &str = "allwinner,sun60i-a733-hdmi";
/// The H5's board check (`test`): flips between the GOP's framebuffer and colour bars, a second each.
const TEST_FLIPS: usize = 6;
const SLOT_TCON_TOP: usize = 7;
const SLOT_TCON_TV: usize = 8;
/// How often the hot-plug line is read.
const POLL_MS: usize = 500;

// The arguments init passes.
struct Args<'a> { compatible: &'a str, clock_khz: u32, screen: Option<(u16, u16)>, pattern: bool, fb: Option<u64>, test: bool, mode: Option<&'a str>, edid: bool, then: Option<&'a str> }

fn args(text: &str) -> Args<'_> {
    let mut args = Args { compatible: "", clock_khz: ccu::PIXEL_KHZ, screen: None, pattern: false, fb: None, test: false, mode: None, edid: false, then: None };
    for word in text.split_whitespace() {
        if let Some(value) = word.strip_prefix("clock=") { args.clock_khz = value.parse().unwrap_or(0); }
        else if let Some(value) = word.strip_prefix("screen=") {
            args.screen = value.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).filter(|&(w, h)| w > 0 && h > 0);
        }
        else if let Some(value) = word.strip_prefix("fb=0x") { args.fb = u64::from_str_radix(value, 16).ok(); }
        else if let Some(value) = word.strip_prefix("mode=") { args.mode = Some(value); }
        else if let Some(value) = word.strip_prefix("then=") { args.then = Some(value); }
        else if word == "edid" { args.edid = true; }
        else if word == "pattern" { args.pattern = true; }
        else if word == "test" { args.test = true; }
        else if word.contains(',') { args.compatible = word; }
    }
    args
}

/// The five windows init lends, each mapped.
struct Board { de: Mmio, hdmi: Mmio, phy: Mmio, top: Mmio, tv: Mmio }
impl Board {
    fn window(&self, block: Block) -> &Mmio {
        match block {
            Block::De => &self.de, Block::Hdmi => &self.hdmi, Block::Phy => &self.phy, Block::TconTop => &self.top, Block::TconTv => &self.tv,
            Block::De2Mixer | Block::H5Tcon => unreachable!("the H5's blocks on the H616"),
        }
    }
}
impl soc::Soc for Board {
    fn read32(&mut self, block: Block, offset: usize) -> u32 { self.window(block).read32(offset) }
    fn write32(&mut self, block: Block, offset: usize, value: u32) { self.window(block).write32(offset, value) }
    fn read8(&mut self, offset: usize) -> u8 { self.hdmi.read8(offset) }
    fn write8(&mut self, offset: usize, value: u8) { self.hdmi.write8(offset, value) }
    fn now_us(&mut self) -> u64 { now_us() }
    fn delay_us(&mut self, us: u32) { delay_us(us) }
}

fn now_us() -> u64 { mind::time::monotonic_ns() / 1000 }
// Whole milliseconds asleep, less than one spun.
fn delay_us(us: u32) {
    if us >= 1000 { mind::time::sleep(us as usize / 1000); return; }
    let end = mind::time::monotonic_ns() + us as u64 * 1000;
    while mind::time::monotonic_ns() < end { core::hint::spin_loop(); }
}

/// The H5's two windows for the flip: DE2's RT-mixer 0, and the TCON TV, which is only read.
struct H5 { mixer: Mmio, tcon: Mmio }
impl soc::Soc for H5 {
    fn read32(&mut self, block: Block, offset: usize) -> u32 {
        match block { Block::De2Mixer => self.mixer.read32(offset), Block::H5Tcon => self.tcon.read32(offset), _ => unreachable!("the H616's blocks on the H5") }
    }
    fn write32(&mut self, block: Block, offset: usize, value: u32) {
        match block { Block::De2Mixer => self.mixer.write32(offset, value), _ => unreachable!("the flip writes only the mixer") }
    }
    fn read8(&mut self, _offset: usize) -> u8 { unreachable!("no HDMI controller on the flip's path") }
    fn write8(&mut self, _offset: usize, _value: u8) { unreachable!("no HDMI controller on the flip's path") }
    fn now_us(&mut self) -> u64 { now_us() }
    fn delay_us(&mut self, us: u32) { delay_us(us) }
}

// A window in `slot`, mapped, holding the bytes the driver uses.
fn map(slot: usize, block: Block) -> Option<Mmio> {
    let (address, need) = block.window();
    if cap_info(slot).0 != CAP_KIND_MMIO { mind::println!("{} NO {:?} REGISTERS (AT {:#x}) IN SLOT {}", TAG, block, address, slot); return None; }
    let window = Mmio::map(slot).ok()?;
    if window.len() < need { mind::println!("{} THE {:?} WINDOW IN SLOT {} IS {} BYTES, FEWER THAN THE {} IT USES", TAG, block, slot, window.len(), need); return None; }
    Some(window)
}

fn probe() -> Option<(Board, Dma)> {
    let board = Board { de: map(SLOT_DEV0, Block::De)?, hdmi: map(SLOT_DEV1, Block::Hdmi)?, phy: map(SLOT_IRQ, Block::Phy)?,
                        top: map(SLOT_TCON_TOP, Block::TconTop)?, tv: map(SLOT_TCON_TV, Block::TconTv)? };
    if cap_info(SLOT_MEM).0 != CAP_KIND_DMA { mind::println!("{} NO DMA REGION IN SLOT_MEM", TAG); return None; }
    let region = Dma::map(SLOT_MEM).ok()?;
    Some((board, region))
}

// What a fault means, in words.
struct Why(hdmi::Fault);
impl core::fmt::Display for Why {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self.0 {
            hdmi::Fault::Unclocked => f.write_str("THE HDMI CONTROLLER'S IDENTITY READS AS ZERO: ITS BUS CLOCK IS GATED OR ITS RESET HELD (THE CCU'S HDMI_BGR_REG, INIT'S TO OPEN)"),
            hdmi::Fault::DdcNak(at) => write!(f, "THE MONITOR DID NOT ANSWER THE DDC READ OF EDID BYTE {}", at),
            hdmi::Fault::DdcTimeout(at) => write!(f, "THE DDC READ OF EDID BYTE {} DID NOT END WITHIN {} MS (IS TCON TV 0'S HDMI PAD SELECTED, THE 24 MHZ HDMI-SLOW CLOCK OPEN?)", at, hdmi::I2C_US / 1000),
            hdmi::Fault::PhyI2c(register) => write!(f, "THE PHY DID NOT TAKE A WRITE TO ITS REGISTER {:#04x} OVER THE CONTROLLER'S PHY I2C", register),
            hdmi::Fault::PhyClock(khz) => write!(f, "THE PHY HAS NO SETTING FOR A {} KHZ PIXEL CLOCK", khz),
            hdmi::Fault::NoLock => write!(f, "THE PHY'S PLL DID NOT LOCK WITHIN {} MS (IS THE HDMI TMDS CLOCK RUNNING, THE PHY OUT OF ITS LOW-POWER STATE?)", hdmi::LOCK_US / 1000),
        }
    }
}

struct Monitor<'a>(&'a edid::Edid);
impl core::fmt::Display for Monitor<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let e = self.0;
        let name = core::str::from_utf8(e.name()).unwrap_or("?");
        write!(f, "{}{}{} {:04X} \"{}\" ({}), EDID {}.{}, {}", e.manufacturer[0] as char, e.manufacturer[1] as char, e.manufacturer[2] as char,
               e.product, name, e.year, e.version, e.revision, if e.hdmi.is_some() { "HDMI" } else { "DVI" })?;
        if let Some(p) = e.preferred() { write!(f, ", PREFERRED {}", Mode(&p))?; }
        Ok(())
    }
}

struct Mode<'a>(&'a timing::Timing);
impl core::fmt::Display for Mode<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let t = self.0;
        let mhz = t.refresh_millihertz();
        write!(f, "{}X{} AT {}.{:03} HZ, {}.{:03} MHZ", t.h_active, t.v_active, mhz / 1000, mhz % 1000, t.pixel_khz / 1000, t.pixel_khz % 1000)
    }
}

/// Eight vertical bars (white, yellow, cyan, green, magenta, red, blue, black) with a white frame: first light's
/// picture before the compositor draws.
fn pattern(region: &mut Dma, base: usize, width: usize, height: usize, pitch: usize) {
    const BARS: [u32; 8] = [0xFFFFFF, 0xFFFF00, 0x00FFFF, 0x00FF00, 0xFF00FF, 0xFF0000, 0x0000FF, 0x000000];
    for y in 0..height {
        for x in 0..width {
            let edge = x < 4 || y < 4 || x + 4 >= width || y + 4 >= height;
            region.write32(base + y * pitch + x * 4, if edge { 0xFFFFFF } else { BARS[x * 8 / width] });
        }
    }
}

// The compositor's answer to an offer or a goodbye, in words.
fn answer(result: mind::sys::Result<Result<(), wit::Error>>) -> &'static str {
    match result {
        Ok(Ok(())) => "TAKEN",
        Ok(Err(wit::Error::NoScreen)) => "REFUSED: NO SCREEN",
        Ok(Err(wit::Error::NoMemory)) => "REFUSED: NO MEMORY",
        Ok(Err(wit::Error::Denied)) => "REFUSED: DENIED",
        Ok(Err(wit::Error::BadScreen)) => "REFUSED: BAD SCREEN (DISPLAY.WIT 1.5 TAKES REGISTER RANGES, NOT A DMA REGION)",
        Err(_) => "NOT ANSWERED (DISPLAY.WIT 1.5 TAKES REGISTER RANGES, NOT A DMA REGION)",
    }
}

/// The driver's state between polls.
struct Driver { board: Board, region: Dma, args_clock: u32, screen: Option<(u16, u16)>, pattern: bool, lit: Option<timing::Timing>, offered: bool }

impl Driver {
    fn plugged(&mut self) {
        let mut bytes = [0u8; pipeline::EDID_BYTES];
        let parsed = match pipeline::read_edid(&mut self.board, &mut bytes) {
            Ok(length) => match pipeline::parse(&bytes[..length]) {
                Ok(e) => { mind::println!("{} MONITOR: {}", TAG, Monitor(&e)); Some(e) }
                Err(error) => { mind::println!("{} THE MONITOR'S EDID IS UNUSABLE ({:?}): ITS MODES UNKNOWN", TAG, error); None }
            },
            Err(fault) => { mind::println!("{} NO EDID: {}", TAG, Why(fault)); None }
        };
        let limits = mode::Limits { clock_khz: self.args_clock, screen: self.screen, region_bytes: self.region.len() };
        let Some((t, why)) = mode::choose(parsed.as_ref(), &limits) else {
            mind::println!("{} THE MONITOR LISTS NO MODE AT THE {} KHZ PIXEL CLOCK INIT MADE{}: NOT LIT", TAG, self.args_clock,
                           if self.screen.is_some() { " AND THE SCREEN'S SIZE" } else { "" });
            return;
        };
        let pitch = t.h_active as u32 * 4;
        let physical = self.region.physical(0);
        let Some(address) = u32::try_from(physical).ok().filter(|&a| a as u64 + pitch as u64 * t.v_active as u64 <= 1 << 32) else {
            mind::println!("{} THE REGION AT {:#x} IS NOT BELOW 4 GIB: THE PLANE TAKES 32-BIT ADDRESSES", TAG, physical);
            return;
        };
        if self.pattern { pattern(&mut self.region, 0, t.h_active as usize, t.v_active as usize, pitch as usize); }
        match pipeline::light(&mut self.board, &t, self.args_clock, pipeline::Scanout { address, pitch }) {
            Ok(lit) => {
                mind::println!("{} LIT: {} ({}), DVI, FROM {:#x} PITCH {}; THE PHY LOCKED IN {} US{}", TAG, Mode(&t), match why {
                    mode::Why::Cea1080p60 => "CTA-861 1080P60, LISTED", mode::Why::Preferred => "ITS PREFERRED MODE",
                    mode::Why::Listed => "THE LARGEST IT LISTS AT THE CLOCK", mode::Why::Assumed => "ASSUMED: NO EDID",
                }, address, pitch, lit.lock_us, if self.pattern { "; COLOUR BARS DRAWN" } else { "" });
                self.lit = Some(t);
                self.offer(&t, pitch);
            }
            Err(fault) => mind::println!("{} NOT LIT: {}", TAG, Why(fault)),
        }
    }

    fn offer(&mut self, t: &timing::Timing, pitch: u32) {
        if cap_info(SLOT_DISPLAY).0 != CAP_KIND_ENDPOINT {
            if self.screen.is_some() { mind::println!("{} THE REGION IS THE FIRST SCREEN: THE COMPOSITOR DRAWS INTO IT", TAG); }
            else { mind::println!("{} NO CLIENT OF THE COMPOSITOR GRANTED: THE REGION IS SHOWN AS IT IS", TAG); }
            return;
        }
        let result = wit::offer_screen(Endpoint(SLOT_DISPLAY), t.h_active, t.v_active, pitch, PixelFormat::Bgr, SLOT_MEM);
        self.offered = matches!(result, Ok(Ok(())));
        mind::println!("{} THE REGION OFFERED TO THE COMPOSITOR AS A {}X{} SCREEN: {}", TAG, t.h_active, t.v_active, answer(result));
    }

    fn unplugged(&mut self) {
        if self.offered {
            mind::println!("{} THE COMPOSITOR TOLD THE SCREEN IS GONE: {}", TAG, answer(wit::screen_gone(Endpoint(SLOT_DISPLAY))));
            self.offered = false;
        }
        if self.lit.take().is_some() { pipeline::dark(&mut self.board); }
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("sunxi_display — driver of the Allwinner H616's HDMI output (DE 3.3, TCON TV, DesignWare HDMI): the monitor's EDID, a mode, a framebuffer scanned out; on the H5, the compositor's frames flipped at vertical blank on U-Boot's mode (DE2).\nUsage: started by init with the node's compatible string, clock=, screen=WxH and pattern; on the H5, fb= and test.");
    let args = args(mind::process::args_str());
    if args.compatible == FLIP_COMPATIBLE { h5(info, &args) }
    if args.compatible == A733_COMPATIBLE { a733_output(info, &args) }
    if !args.compatible.is_empty() && !COMPATIBLE.contains(&args.compatible) {
        mind::println!("{} {} IS NO HDMI OUTPUT THIS DRIVER SERVES: NOT DRIVEN", TAG, args.compatible);
        idle();
    }
    let Some((mut board, region)) = probe() else { mind::println!("{} NO DEVICE: NOT DRIVEN", TAG); idle() };
    let id = match pipeline::start(&mut board) {
        Ok(id) => id,
        Err(fault) => { mind::println!("{} {}: NOT DRIVEN", TAG, Why(fault)); idle() }
    };
    let version = (id.design as u16) << 8 | id.revision as u16;
    mind::println!("{} {}: HDMI TX V{:X}.{:03X} (PRODUCT {:02X} {:02X}, PHY TYPE {:02X}); REGION {} KIB AT {:#x}{}; PIXEL CLOCK {} KHZ (INIT'S); POLLED",
                   TAG, if args.compatible.is_empty() { "NO COMPATIBLE STRING" } else { args.compatible }, version >> 12, version & 0xFFF,
                   id.product[0], id.product[1], id.phy, region.len() >> 10, region.physical(0),
                   if args.screen.is_some() { ", THE FIRST SCREEN" } else { "" }, args.clock_khz);
    let mut driver = Driver { board, region, args_clock: args.clock_khz, screen: args.screen, pattern: args.pattern, lit: None, offered: false };
    let mut present = false;
    loop {
        let now = hdmi::hpd(&mut driver.board);
        if now != present {
            present = now;
            if now { mind::println!("{} A MONITOR IS PLUGGED IN", TAG); driver.plugged(); }
            else { mind::println!("{} NO MONITOR ON THE HOT-PLUG LINE", TAG); driver.unplugged(); }
        }
        mind::time::sleep(POLL_MS);
    }
}

// Nothing to drive: the grant held, nothing more done with it.
fn idle() -> ! { loop { mind::time::sleep(3_600_000); } }

// The A733 (205-DRV-0142): the HDMI output the firmware lit, read back and said; with `mode=`, re-timed by a733.rs's
// steps, and the firmware's 1080p60 put back by the same steps if one fails. The DE keeps scanning the boot screen, so
// a smaller mode shows its top left. Slots: SLOT_DEV0 the DE, SLOT_DEV1 the HDMI node (the controller at 0, its top PHY
// at a733::TOP_PHY), SLOT_TCON_TV TCON TV 0.
fn a733_output(info: &BootInfo, args: &Args) -> ! {
    let map = |slot| if cap_info(slot).0 == CAP_KIND_MMIO { Mmio::map(slot).ok() } else { None };
    let (Some(de), Some(hdmi), Some(tv)) = (map(SLOT_DEV0), map(SLOT_DEV1), map(SLOT_TCON_TV)) else {
        mind::println!("{} A733: THE DE, HDMI OR TCON TV WINDOW NOT LENT: NOT DRIVEN", TAG);
        idle()
    };
    let say_now = |when: &str| {
        let running = a733::running(tv.read32(a733::TCON_CTL), tv.read32(a733::TCON_BASIC2), tv.read32(a733::TCON_BASIC3), tv.read32(a733::TCON_BASIC4));
        mind::println!("{} A733 HDMI {}: TCON TV {:?} (W, H, HT, VT), TOP PHY PLL {:#010x}, PHY_STAT0 {:#04x}, DE OUTPUT {:#010x}, LAYER {:#010x} AT {:#010x}, ASU {:#x} OUT {:#010x}",
            TAG, when, running, hdmi.read32(a733::TOP_PHY + 0x20), hdmi.read8(a733::PHY_STAT0), de.read32(a733::DE_SIZES[0]), de.read32(a733::DE_SIZES[1]), de.read32(0x10_1018), de.read32(a733::ASU_CTL), de.read32(a733::ASU + 0x40));
    };
    say_now("AS THE FIRMWARE LEFT IT");
    // The mode: the one `mode=` names, else the sink's preferred one where `edid` asks and this driver has its rows,
    // else the firmware's 1080p60.
    let chosen = if let Some(name) = args.mode { a733::timing(name).ok_or(name) } else if args.edid { Ok(a733_from_edid(&hdmi)) } else { Ok(a733::CEA_1080P60) };
    let t = match chosen {
        Ok(t) => t,
        Err(name) => { mind::println!("{} A733: {} IS NOT A MODE THIS DRIVER SETS: THE FIRMWARE'S KEPT", TAG, name); idle() }
    };
    a733_set(info, &de, &hdmi, &tv, &t, &say_now);
    // A second mode later in the same boot (`then=`), so one boot shows both (the bench's self-view).
    if let Some(t) = args.then.and_then(a733::timing) {
        let _ = mind::time::sleep(A733_THEN_MS);
        mind::println!("{} A733: {} S ON, THE SECOND MODE ASKED: {}x{}", TAG, A733_THEN_MS / 1000, t.width, t.height);
        a733_set(info, &de, &hdmi, &tv, &t, &say_now);
    }
    idle()
}

/// How long the first mode stays before `then=`'s.
const A733_THEN_MS: usize = 40_000;

// `t` set unless it runs already; a failed step puts the firmware's 1080p60 back.
fn a733_set(info: &BootInfo, de: &Mmio, hdmi: &Mmio, tv: &Mmio, t: &a733::Timing, say_now: &dyn Fn(&str)) {
    if t.width > info.width as u32 || t.height > info.height as u32 {
        return mind::println!("{} A733: {}x{} IS LARGER THAN THE BOOT SCREEN {}x{}: NOT SET", TAG, t.width, t.height, info.width, info.height);
    }
    let running = a733::running(tv.read32(a733::TCON_CTL), tv.read32(a733::TCON_BASIC2), tv.read32(a733::TCON_BASIC3), tv.read32(a733::TCON_BASIC4));
    if running == Some((t.width, t.height, t.htotal(), t.vtotal())) {
        return mind::println!("{} A733 HDMI: {}x{} RUNS ALREADY: NOTHING WRITTEN", TAG, t.width, t.height);
    }
    let start = mind::time::monotonic_ns();
    let source = (info.width as u32, info.height as u32);
    match a733_steps(de, hdmi, tv, t, source) {
        Ok(()) => {
            mind::println!("{} A733 HDMI RE-TIMED TO {}x{} AT {} KHZ (VIC {}) IN {} MS; THE {}x{} BOOT SCREEN {}", TAG, t.width, t.height, t.khz, t.vic, (mind::time::monotonic_ns() - start) / 1_000_000,
                source.0, source.1, if (t.width, t.height) == source { "SHOWN AS IT IS" } else { "SCALED TO IT BY VCH0'S ASU" });
            say_now("NOW");
        }
        Err((k, step)) => {
            mind::println!("{} A733 HDMI: STEP {} ({:?}) FAILED: THE FIRMWARE'S 1920x1080 PUT BACK", TAG, k, step);
            match a733_steps(de, hdmi, tv, &a733::CEA_1080P60, source) {
                Ok(()) => say_now("PUT BACK"),
                Err((k, step)) => mind::println!("{} A733 HDMI: PUTTING 1080P60 BACK FAILED AT STEP {} ({:?}): THE NEXT BOOT'S FIRMWARE LIGHTS IT", TAG, k, step),
            }
        }
    }
}

// The sink's EDID over the controller's DDC master, its name and preferred timing said, and the mode for it: that
// timing where this driver has its rows, else the firmware's 1080p60.
fn a733_from_edid(hdmi: &Mmio) -> a733::Timing {
    let mut bytes = [0u8; 2 * edid::BLOCK];
    let read = match a733_edid(hdmi, &mut bytes) {
        Ok(n) => n,
        Err(why) => { mind::println!("{} A733 EDID NOT READ: {}: 1920x1080", TAG, why); return a733::CEA_1080P60 }
    };
    let parsed = match edid::Edid::parse(&bytes[..read]) {
        Ok(e) => e,
        Err(e) => { mind::println!("{} A733 EDID OF {} BYTES NOT TAKEN: {:?}: 1920x1080", TAG, read, e); return a733::CEA_1080P60 }
    };
    let name = core::str::from_utf8(parsed.name()).unwrap_or("?").trim();
    let Some(p) = parsed.preferred() else { mind::println!("{} A733 EDID ({} BYTES) OF \"{}\": NO PREFERRED TIMING: 1920x1080", TAG, read, name); return a733::CEA_1080P60 };
    let chosen = a733::for_preferred(p.pixel_khz, p.h_active as u32, p.v_active as u32);
    mind::println!("{} A733 EDID ({} BYTES) OF \"{}\": PREFERRED {}x{} AT {} KHZ (TOTAL {}x{}); {}", TAG, read, name, p.h_active, p.v_active, p.pixel_khz,
        p.h_active + p.h_front + p.h_sync + p.h_back, p.v_active + p.v_front + p.v_sync + p.v_back,
        if chosen.is_some() { "SET AS IT IS" } else { "NO ROWS FOR IT HERE: 1920x1080" });
    chosen.unwrap_or(a733::CEA_1080P60)
}

// The EDID's blocks over the DesignWare DDC master, as the pinned firmware's MindDdcRead reads them
// (tools/a733_firmware/display_mode.h): slave 0x50, standard mode at 24 MHz, one byte a read, each polled for done.
fn a733_edid(hdmi: &Mmio, out: &mut [u8; 2 * edid::BLOCK]) -> Result<usize, &'static str> {
    const IH_I2CM_STAT0: usize = 0x0105;
    const IH_MUTE_I2CM_STAT0: usize = 0x0185;
    hdmi.write8(0x7E09, 0);
    a733_pause(100);
    hdmi.write8(0x7E07, 0);
    for (offset, value) in [(0x7E0B, 0), (0x7E0C, 221), (0x7E0D, 0), (0x7E0E, 245), (0x7E05, 0), (0x7E06, 0)] { hdmi.write8(offset, value); }
    hdmi.write8(IH_MUTE_I2CM_STAT0, 3);
    for (offset, value) in [(0x7E00, 0x50), (0x7E08, 0x30), (0x7E0A, 0)] { hdmi.write8(offset, value); }
    let mut length = edid::BLOCK;
    let mut at = 0;
    while at < length {
        hdmi.write8(IH_I2CM_STAT0, 3);
        hdmi.write8(0x7E01, at as u8);
        hdmi.write8(0x7E04, 1);
        let mut status = 0;
        for _ in 0..100 {
            a733_pause(100);
            status = hdmi.read8(IH_I2CM_STAT0) & 3;
            if status != 0 { break; }
        }
        hdmi.write8(IH_I2CM_STAT0, status);
        match status { 2 => {}, 0 => return Err("NO ANSWER"), _ => return Err("THE SINK REFUSED A READ") }
        out[at] = hdmi.read8(0x7E03);
        if at == 126 {
            if out[at] > 1 { length = 2 * edid::BLOCK; } else { length = edid::BLOCK * (1 + out[at] as usize); }
        }
        at += 1;
    }
    Ok(length)
}

// a733.rs's steps for `t` on the three windows: the first that fails, and where.
fn a733_steps(de: &Mmio, hdmi: &Mmio, tv: &Mmio, t: &a733::Timing, source: (u32, u32)) -> Result<(), (usize, a733::Step)> {
    use a733::{Block as B, Step};
    let (steps, n) = a733::steps(t, source).ok_or((0, Step::Pause(0)))?;
    let word = |block: B, offset: usize| -> (&Mmio, usize) {
        match block { B::Dw => (hdmi, offset), B::TopPhy => (hdmi, a733::TOP_PHY + offset), B::Tcon => (tv, offset), B::De => (de, offset) }
    };
    for (k, step) in steps[..n].iter().enumerate() {
        let done = match *step {
            Step::Write8(offset, value) => { hdmi.write8(offset, value); true }
            Step::Mask8(offset, mask, on) => { let v = hdmi.read8(offset); hdmi.write8(offset, if on { v | mask } else { v & !mask }); true }
            Step::Touch8(offset) => { hdmi.write8(offset, hdmi.read8(offset)); true }
            Step::Write32(block, offset, value) => { let (w, at) = word(block, offset); w.write32(at, value); true }
            Step::Update32(block, offset, clear, set) => { let (w, at) = word(block, offset); w.write32(at, (w.read32(at) & !clear) | set); true }
            Step::WaitPllLock => a733_wait(|| hdmi.read32(a733::TOP_PHY + 0x40) & 1 != 0, 200, 100),
            Step::PhyI2c(address, data) => a733_phy_write(hdmi, address, data),
            Step::WaitTmdsLock => a733_wait(|| hdmi.read8(a733::PHY_STAT0) & 1 != 0, 500, 5),
            Step::Pause(us) => { a733_pause(us); true }
        };
        if !done { return Err((k, *step)); }
    }
    Ok(())
}

// One Synopsys PHY register over the controller's PHY I2C master: done, or its error or no answer in 10 ms.
fn a733_phy_write(hdmi: &Mmio, address: u8, data: u16) -> bool {
    hdmi.write8(a733::IH_I2CMPHY_STAT0, 0x03);
    hdmi.write8(a733::PHY_I2CM_ADDRESS, address);
    hdmi.write8(a733::PHY_I2CM_DATAO_1, (data >> 8) as u8);
    hdmi.write8(a733::PHY_I2CM_DATAO_0, data as u8);
    hdmi.write8(a733::PHY_I2CM_OPERATION, 0x10);
    for _ in 0..1000 {
        a733_pause(10);
        let status = hdmi.read8(a733::IH_I2CMPHY_STAT0);
        if status != 0 { hdmi.write8(a733::IH_I2CMPHY_STAT0, status); return status & 0x01 == 0; }
    }
    false
}

fn a733_wait(ready: impl Fn() -> bool, tries: u32, us: u32) -> bool {
    for _ in 0..tries { if ready() { return true; } a733_pause(us); }
    ready()
}

// A pause of `us` microseconds: slept by the millisecond, spun below it.
fn a733_pause(us: u32) {
    if us >= 1000 { let _ = mind::time::sleep(us as usize / 1000); return; }
    let end = mind::time::monotonic_ns() + us as u64 * 1000;
    while mind::time::monotonic_ns() < end { core::hint::spin_loop(); }
}

// --- The H5: page flips on U-Boot's mode (100004-DRV-0125) ---

struct Refused(flip::Refusal, flip::Screen, flip::Region);
impl core::fmt::Display for Refused {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let Refused(why, screen, region) = self;
        match *why {
            flip::Refusal::MixerOff => f.write_str("DE2'S MIXER 0 IS OFF"),
            flip::Refusal::MixerSize(size) => write!(f, "THE MIXER'S OUTPUT IS {}X{}, NOT THE SCREEN'S {}X{}", (size & 0x1FFF) + 1, (size >> 16 & 0x1FFF) + 1, screen.width, screen.height),
            flip::Refusal::Layer(l) => write!(f, "UI CHANNEL 1'S LAYER 0 IS NOT THE SCREEN'S XRGB8888 (ATTR {:#x}, SIZE {:#x}, PITCH {}, AT {:#x})", l.attr, l.size, l.pitch, l.address),
            flip::Refusal::Address(at) => write!(f, "THE LAYER SCANS {:#x}: NEITHER THE GOP'S FRAMEBUFFER{} NOR A BUFFER OF THE REGION BELOW 4 GIB", at,
                                                 if screen.fb.is_none() { " (NO fb= GIVEN)" } else { "" }),
            flip::Refusal::Region => write!(f, "THE REGION, {} BYTES AT {:#x}, HOLDS NO {}-BYTE BUFFER BELOW 4 GIB APART FROM THE GOP'S", region.len, region.physical, screen.frame_bytes()),
            flip::Refusal::TconOff => f.write_str("THE TCON OR ITS CHANNEL 1 IS OFF"),
            flip::Refusal::TconLines(lines) => write!(f, "THE TCON SHOWS {} LINES, NOT THE SCREEN'S {}", lines, screen.height),
            flip::Refusal::Stopped => write!(f, "THE TCON'S LINE COUNTER DOES NOT MOVE IN {} MS", flip::STOPPED_US / 1000),
            flip::Refusal::Pending => f.write_str("A LOAD OF THE MIXER'S REGISTERS ASKED FOR BEFORE NEVER HAPPENED"),
        }
    }
}

struct Failed(flip::Fault);
impl core::fmt::Display for Failed {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self.0 {
            flip::Fault::NoBuffer(k) => write!(f, "NO BUFFER {}", k),
            flip::Fault::Busy => f.write_str("A LOAD IS STILL PENDING: NOTHING WRITTEN"),
            flip::Fault::Broken => f.write_str("AN EARLIER FLIP WAS GIVEN UP"),
            flip::Fault::NotTaken { frames } => write!(f, "THE MIXER DID NOT LOAD IT IN {} FRAMES: THE LAYER POINTED BACK AT THE GOP'S FRAMEBUFFER, NO MORE FLIPS", frames),
            flip::Fault::Stopped => f.write_str("THE SCAN STOPPED: THE LAYER POINTED BACK AT THE GOP'S FRAMEBUFFER, NO MORE FLIPS"),
        }
    }
}

// A flip, or the way back to the GOP's framebuffer (`buffer` 0), asked for and waited for, said.
fn flipped(flipper: &mut flip::Flipper, board: &mut H5, buffer: usize, why: &str) -> bool {
    let done = if buffer == 0 { flipper.back(board) } else { flipper.flip(board, buffer).and_then(|_| flipper.wait(board)) };
    match done {
        Ok(d) => { mind::println!("{} {}: BUFFER {} SCANNED AFTER {} FRAME STARTS, IN {} US", TAG, why, d.buffer, d.frames, d.waited_us); true }
        Err(fault) => { mind::println!("{} {}: BUFFER {} NOT FLIPPED: {}", TAG, why, buffer, Failed(fault)); false }
    }
}

fn h5(info: &BootInfo, args: &Args) -> ! {
    let (Some(mixer), Some(tcon)) = (map(SLOT_DEV0, Block::De2Mixer), map(SLOT_DEV1, Block::H5Tcon)) else { mind::println!("{} NO DEVICE: NOT DRIVEN", TAG); idle() };
    if cap_info(SLOT_MEM).0 != CAP_KIND_DMA { mind::println!("{} NO DMA REGION IN SLOT_MEM: NOTHING TO FLIP TO", TAG); idle() }
    let Ok(mut region) = Dma::map(SLOT_MEM) else { mind::println!("{} THE REGION IN SLOT_MEM DID NOT MAP", TAG); idle() };
    if info.pixel_format != PIXEL_BGR || info.width == 0 { mind::println!("{} NO BGR SCREEN FROM THE LOADER: NOTHING TO FLIP", TAG); idle() }
    let mut board = H5 { mixer, tcon };
    let screen = flip::Screen { width: info.width as u32, height: info.height as u32, stride: info.stride as u32, fb: args.fb };
    let span = flip::Region { physical: region.physical(0), len: region.len() as u64 };
    let mut flipper = match flip::adopt(&mut board, screen, span) {
        Ok(flipper) => flipper,
        Err(why) => { mind::println!("{} {}: U-BOOT'S SCAN-OUT NOT TAKEN: {}; NOTHING WRITTEN", TAG, FLIP_COMPATIBLE, Refused(why, screen, span)); idle() }
    };
    let (s, hz_milli) = (flipper.scan, 1_000_000_000_000 / (flipper.scan.frame_us().max(1) * 1000));
    mind::println!("{} {}: U-BOOT'S SCAN-OUT TAKEN AS IT IS: {}X{} FROM {:#x}, PITCH {}, XRGB8888; THE TCON SCANS {} LINES, {} SHOWN, START DELAY {}, A LINE EVERY {} NS ({}.{:03} HZ, MEASURED); BUFFERS 1 TO {} IN THE REGION FROM {:#x}; NOTHING WRITTEN",
                   TAG, FLIP_COMPATIBLE, screen.width, screen.height, flipper.buffers[0], screen.stride * 4, s.total, s.active, s.start_delay, s.line_ns,
                   hz_milli / 1000, hz_milli % 1000, flipper.count - 1, flipper.buffers[1]);
    // A driver started again may find a buffer of the region on the screen.
    if flipper.front != 0 && !flipped(&mut flipper, &mut board, 0, "BACK TO THE GOP'S FRAMEBUFFER") { idle() }
    if args.test {
        let frame = screen.frame_bytes() as usize;
        for k in 1..flipper.count { pattern(&mut region, (k - 1) * frame, screen.width as usize, screen.height as usize, screen.stride as usize * 4); }
        for n in 0..TEST_FLIPS {
            let buffer = if n % 2 == 0 { 1 + n / 2 % (flipper.count - 1) } else { 0 };
            if !flipped(&mut flipper, &mut board, buffer, "TEST FLIP") { idle() }
            mind::time::sleep(1000);
        }
        if !flipped(&mut flipper, &mut board, 0, "TEST DONE, BACK TO THE GOP'S FRAMEBUFFER") { idle() }
    }
    if cap_info(SLOT_DISPLAY).0 != CAP_KIND_ENDPOINT {
        mind::println!("{} NO CLIENT OF THE COMPOSITOR GRANTED: NO FLIPS; THE COMPOSITOR DRAWS INTO THE GOP'S FRAMEBUFFER AS IT IS SCANNED", TAG);
        idle()
    }
    let end = frames::run(&mut flipper, &mut board, &mut Client(Endpoint(SLOT_DISPLAY)), &mut say);
    match end {
        frames::End::NotOffered(_) => mind::println!("{} NO FLIPS: THE COMPOSITOR DRAWS INTO THE GOP'S FRAMEBUFFER AS IT IS SCANNED", TAG),
        frames::End::GaveUp { fault, gone } => mind::println!("{} FLIPS ENDED: {}; THE COMPOSITOR TOLD THE SCREEN IS GONE: {}", TAG, Failed(fault), Answer(gone)),
        frames::End::Compositor { why, back, gone } =>
            mind::println!("{} FLIPS ENDED: THE COMPOSITOR'S NEXT-FRAME {}; {}; THE COMPOSITOR TOLD THE SCREEN IS GONE: {}", TAG, Answer(Err(why)), Back(back), Answer(gone)),
    }
    idle()
}

/// The client of the compositor init granted, badged BADGE_FLIP: display.wit 1.6's calls.
struct Client(Endpoint);
impl frames::Compositor for Client {
    fn offer_buffers(&mut self, count: u8, width: u32, height: u32, pitch: u32) -> Result<(), frames::Refused> { refused(wit::offer_buffers(self.0, count, width, height, pitch)) }
    fn next_frame(&mut self, shown: u8) -> Result<u8, frames::Refused> { refused(wit::next_frame(self.0, shown)) }
    fn screen_gone(&mut self) -> Result<(), frames::Refused> { refused(wit::screen_gone(self.0)) }
}

fn refused<T>(result: mind::sys::Result<Result<T, wit::Error>>) -> Result<T, frames::Refused> {
    match result {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(wit::Error::NoScreen)) => Err(frames::Refused::NoScreen),
        Ok(Err(wit::Error::NoMemory)) => Err(frames::Refused::NoMemory),
        Ok(Err(wit::Error::Denied)) => Err(frames::Refused::Denied),
        Ok(Err(wit::Error::BadScreen)) => Err(frames::Refused::BadScreen),
        Err(_) => Err(frames::Refused::NoAnswer),
    }
}

// The compositor's answer to a call of 1.6, in words.
struct Answer(Result<(), frames::Refused>);
impl core::fmt::Display for Answer {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.write_str(match self.0 {
            Ok(()) => "TAKEN",
            Err(frames::Refused::NoScreen) => "REFUSED: NO SCREEN",
            Err(frames::Refused::NoMemory) => "REFUSED: NO MEMORY",
            Err(frames::Refused::Denied) => "REFUSED: DENIED",
            Err(frames::Refused::BadScreen) => "REFUSED: BAD SCREEN",
            Err(frames::Refused::NoAnswer) => "NOT ANSWERED",
        })
    }
}

// The way back to the GOP's framebuffer when the compositor stopped answering.
struct Back(Result<flip::Flipped, flip::Fault>);
impl core::fmt::Display for Back {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self.0 {
            Ok(d) => write!(f, "BACK TO THE GOP'S FRAMEBUFFER: BUFFER {} SCANNED AFTER {} FRAME STARTS, IN {} US", d.buffer, d.frames, d.waited_us),
            Err(fault) => write!(f, "BACK TO THE GOP'S FRAMEBUFFER: NOT FLIPPED: {}", Failed(fault)),
        }
    }
}

// The loop's lines: the offer, the first flip, a flip missed (the first 8, then each power of two), and a count a minute.
fn say(note: frames::Note) {
    match note {
        frames::Note::Offered { count, width, height, pitch, answer } =>
            mind::println!("{} {} BUFFERS OF THE REGION OFFERED TO THE COMPOSITOR (DISPLAY.WIT 1.6), {}X{} PITCH {}: {}", TAG, count, width, height, pitch, Answer(answer)),
        frames::Note::First(d) => mind::println!("{} FIRST FLIP: BUFFER {} SCANNED AFTER {} FRAME STARTS, IN {} US; ASKED AT LINE {}, LOAD SEEN AT LINE {}", TAG, d.buffer, d.frames, d.waited_us, d.asked_line, d.seen_line),
        frames::Note::Missed { buffer, fault, total, kept } => if total <= 8 || total.is_power_of_two() {
            mind::println!("{} FLIP TO BUFFER {} MISSED ({} SO FAR): {}; BUFFER {} KEPT ON THE SCREEN", TAG, buffer, total, Failed(fault), kept)
        },
        frames::Note::Minute(t) => mind::println!("{} FLIPS IN {} S: {} TAKEN, {} MISSED; LONGEST WAIT {} US, AT MOST {} FRAME STARTS; LOADS SEEN AT LINES {}..{}", TAG,
                                                   t.span_us / 1_000_000, t.taken, t.missed, t.longest_us, t.most_frames, t.min_seen_line, t.max_seen_line),
    }
}
