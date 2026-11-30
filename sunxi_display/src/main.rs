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
use mind::abi::{BootInfo, CAP_KIND_DMA, CAP_KIND_ENDPOINT, CAP_KIND_MMIO, SLOT_DEV0, SLOT_DEV1, SLOT_DISPLAY, SLOT_IRQ, SLOT_MEM};
use mind::dev::{cap_info, Dma, Mmio};
use mind::idl::display::{self as wit, PixelFormat};
use mind::ipc::Endpoint;

mod ccu;
mod de33;
#[allow(dead_code)]
#[path = "../../display/src/edid.rs"]
mod edid;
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
const SLOT_TCON_TOP: usize = 7;
const SLOT_TCON_TV: usize = 8;
/// How often the hot-plug line is read.
const POLL_MS: usize = 500;

// The arguments init passes.
struct Args<'a> { compatible: &'a str, clock_khz: u32, screen: Option<(u16, u16)>, pattern: bool }

fn args(text: &str) -> Args<'_> {
    let mut args = Args { compatible: "", clock_khz: ccu::PIXEL_KHZ, screen: None, pattern: false };
    for word in text.split_whitespace() {
        if let Some(value) = word.strip_prefix("clock=") { args.clock_khz = value.parse().unwrap_or(0); }
        else if let Some(value) = word.strip_prefix("screen=") {
            args.screen = value.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).filter(|&(w, h)| w > 0 && h > 0);
        }
        else if word == "pattern" { args.pattern = true; }
        else if word.contains(',') { args.compatible = word; }
    }
    args
}

/// The five windows init lends, each mapped.
struct Board { de: Mmio, hdmi: Mmio, phy: Mmio, top: Mmio, tv: Mmio }
impl Board {
    fn window(&self, block: Block) -> &Mmio {
        match block { Block::De => &self.de, Block::Hdmi => &self.hdmi, Block::Phy => &self.phy, Block::TconTop => &self.top, Block::TconTv => &self.tv }
    }
}
impl soc::Soc for Board {
    fn read32(&mut self, block: Block, offset: usize) -> u32 { self.window(block).read32(offset) }
    fn write32(&mut self, block: Block, offset: usize, value: u32) { self.window(block).write32(offset, value) }
    fn read8(&mut self, offset: usize) -> u8 { self.hdmi.read8(offset) }
    fn write8(&mut self, offset: usize, value: u8) { self.hdmi.write8(offset, value) }
    fn now_us(&mut self) -> u64 { mind::time::monotonic_ns() / 1000 }
    fn delay_us(&mut self, us: u32) {
        if us >= 1000 { mind::time::sleep(us as usize / 1000); return; }
        let end = mind::time::monotonic_ns() + us as u64 * 1000;
        while mind::time::monotonic_ns() < end { core::hint::spin_loop(); }
    }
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
            hdmi::Fault::DdcTimeout(at) => write!(f, "THE DDC READ OF EDID BYTE {} DID NOT END WITHIN {} MS (IS THE 24 MHZ HDMI-SLOW CLOCK OPEN?)", at, hdmi::I2C_US / 1000),
            hdmi::Fault::PhyI2c(register) => write!(f, "THE PHY DID NOT TAKE A WRITE TO ITS REGISTER {:#04x} OVER THE CONTROLLER'S PHY I2C", register),
            hdmi::Fault::PhyClock(khz) => write!(f, "THE PHY HAS NO SETTING FOR A {} KHZ PIXEL CLOCK", khz),
            hdmi::Fault::NoLock => write!(f, "THE PHY'S PLL DID NOT LOCK WITHIN {} MS (IS THE HDMI TMDS CLOCK RUNNING?)", hdmi::LOCK_US / 1000),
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
fn pattern(region: &mut Dma, width: usize, height: usize, pitch: usize) {
    const BARS: [u32; 8] = [0xFFFFFF, 0xFFFF00, 0x00FFFF, 0x00FF00, 0xFF00FF, 0xFF0000, 0x0000FF, 0x000000];
    for y in 0..height {
        for x in 0..width {
            let edge = x < 4 || y < 4 || x + 4 >= width || y + 4 >= height;
            region.write32(y * pitch + x * 4, if edge { 0xFFFFFF } else { BARS[x * 8 / width] });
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
        if self.pattern { pattern(&mut self.region, t.h_active as usize, t.v_active as usize, pitch as usize); }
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
fn main(_info: &'static BootInfo) {
    mind::about!("sunxi_display — driver of the Allwinner H616's HDMI output (DE 3.3, TCON TV, DesignWare HDMI): the monitor's EDID, a mode, a framebuffer scanned out.\nUsage: started by init with the node's compatible string, clock=, screen=WxH and pattern.");
    let args = args(mind::process::args_str());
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
