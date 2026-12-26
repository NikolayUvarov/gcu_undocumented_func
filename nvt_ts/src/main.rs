#![no_std]
#![no_main]
// Ring 3 driver of a Novatek NT36xxx touch panel on SPI (100005-DRV-0145): the POCO C40's NT36525B, a touch and display
// driver chip on the JLQ JR510's ssi1 with its select on GPIO 65. The chip is told apart by its trim ID, its firmware
// written into its SRAM (the chip keeps none), then its event buffer polled every POLL_MS: no interrupt is bound. The
// first finger down moves the pointer as a tablet's does, with the left button held, to the focused task through the
// input privilege; the compositor and wm take it as they take a tablet's.
// Slots: SLOT_DEV0 the SPI controller's page; SLOT_DEV1 the GPIO block's page (its writes name the pins they change);
// SLOT_MEM, when lent, the firmware file as memory, else SLOT_FILE, a read-only scope of data/firmware/novatek/; SLOT_PRIV the input
// privilege, without which touches are only logged. The controller's clocks and the pins' functions are U-Boot's to set (mind_touch).
// Arguments: nvt_ts/src/args.rs.
use mind::abi::{pointer_absolute, BootInfo, CAP_KIND_ENDPOINT, CAP_KIND_INPUT, CAP_KIND_MEMORY, CAP_KIND_MMIO, POINTER_LEFT, POINTER_SCALE, SLOT_DEV0, SLOT_DEV1, SLOT_FILE, SLOT_MEM, SLOT_PRIV};
use mind::dev::{cap_info, input_key, Mmio};
use mind::ipc::Endpoint;
use mind::mem::{Mapping, Pages};

mod args;
mod fw;
mod nvt;
mod report;
mod ssi;
mod usb_id;

use args::{args, Pinned};
use nvt::{Map, Nvt};
use report::{Pointer, Report};
use ssi::Ssi;

#[path = "../../common/panel_turn.rs"]
#[allow(dead_code)]
mod panel_turn;
const TAG: &str = "[NVT_TS]";
const POLL_MS: usize = 10;
/// Watchdog patterns in a row before the firmware is written again (NVT_TOUCH_WDT_RECOVERY's count).
const WATCHDOG_REPORTS: u32 = 10;

struct Regs { ssi: Mmio, gpio: Mmio }
impl ssi::Bus for Regs {
    fn ssi_read(&mut self, offset: usize) -> u32 { self.ssi.read32(offset) }
    fn ssi_write(&mut self, offset: usize, value: u32) { self.ssi.write32(offset, value) }
    fn gpio_read(&mut self, offset: usize) -> u32 { self.gpio.read32(offset) }
    fn gpio_write(&mut self, offset: usize, value: u32) { self.gpio.write32(offset, value) }
}

struct Port(Ssi<Regs>);
impl nvt::Spi for Port {
    type Fault = ssi::Fault;
    fn transfer(&mut self, tx: &[u8], rx: &mut [u8]) -> Result<(), ssi::Fault> { self.0.transfer(tx, rx) }
}

struct Sleep;
impl nvt::Clock for Sleep { fn sleep_ms(&mut self, ms: u32) { mind::time::sleep(ms as usize); } }

// Where the firmware's bytes are kept while the driver runs.
enum Held { Lent(Mapping), Read(Pages) }
impl Held { fn bytes(&self, n: usize) -> &[u8] { match self { Held::Lent(m) => &m.as_slice()[..n], Held::Read(p) => &p.as_slice()[..n] } } }

// The fields are read through Debug, in the log.
#[allow(dead_code)]
#[derive(Debug)]
enum Missing { Lent(usize), NoGrant, Open(mind::fs::Error), Size(usize), Memory, Read, Hash }

// The firmware from SLOT_MEM when init lent it, else from data/firmware/novatek/; checked by size and SHA-256.
fn firmware(pinned: &Pinned) -> Result<(Held, &'static str), Missing> {
    let kind = cap_info(SLOT_MEM).0;
    if kind == CAP_KIND_MEMORY || kind == CAP_KIND_MMIO {
        let map = Mapping::new(SLOT_MEM).map_err(|_| Missing::Lent(0))?;
        if map.len() < pinned.bytes { return Err(Missing::Lent(map.len())); }
        if mind::sha256::digest(&map.as_slice()[..pinned.bytes]) != pinned.sha256 { return Err(Missing::Hash); }
        return Ok((Held::Lent(map), "LENT BY INIT"));
    }
    // The firmware's directory alone, read-only, in SLOT_FILE (SLOT_VFS is SLOT_DEV1, the GPIO block's page).
    if cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT { return Err(Missing::NoGrant); }
    mind::fs::use_scope(Endpoint(SLOT_FILE), args::FIRMWARE_DIR.trim_end_matches('/'));
    let mut path = mind::util::FixedBuf::<64>::new();
    let _ = core::fmt::Write::write_fmt(&mut path, format_args!("{}{}", args::FIRMWARE_DIR, pinned.name));
    mind::idl::wire::with_timeout(2_000, || {
        let mut file = mind::fs::File::open(path.as_str()).map_err(Missing::Open)?;
        if file.size() != pinned.bytes { return Err(Missing::Size(file.size())); }
        let mut pages = Pages::new(pinned.bytes).ok_or(Missing::Memory)?;
        for chunk in pages.as_mut_slice()[..pinned.bytes].chunks_mut(mind::fs::CHUNK) {
            if file.read(chunk).map_err(|_| Missing::Read)? != chunk.len() { return Err(Missing::Read); }
        }
        if mind::sha256::digest(&pages.as_slice()[..pinned.bytes]) != pinned.sha256 { return Err(Missing::Hash); }
        Ok((Held::Read(pages), "FROM data/firmware/novatek/"))
    })
}

// The firmware written and the chip started on it; its information.
fn start(nvt: &mut Nvt<Port, Sleep>, map: &Map, image: &fw::Image) -> Result<nvt::Info, nvt::Fault<ssi::Fault>> {
    let begun = mind::time::uptime_ms();
    nvt.download(map, image)?;
    let info = nvt.info(map)?;
    nvt.set_page(map.event_buf)?;
    mind::println!("{} FIRMWARE {:#04x} RUNNING AFTER {} MS: {}x{} CHANNELS, {}x{} POINTS, PID {:#06x}", TAG, info.version,
        mind::time::uptime_ms() - begun, info.x_num, info.y_num, info.x_max, info.y_max, info.pid);
    Ok(info)
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("nvt_ts — driver of a Novatek NT36xxx touch panel on SPI (the POCO C40's NT36525B on the JLQ JR510's ssi1): its firmware written into the chip, the first finger as the pointer.\nUsage: started by init with the panel's compatible string and clock=, cs=, irq=; firmware from data/firmware/novatek/.");
    let a = args(mind::process::args_str());
    if a.compatible != args::COMPATIBLE {
        mind::println!("{} {} IS NO TOUCH PANEL THIS DRIVER SERVES: NOT DRIVEN", TAG, if a.compatible.is_empty() { "NO COMPATIBLE STRING" } else { a.compatible });
        return;
    }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO || cap_info(SLOT_DEV1).0 != CAP_KIND_MMIO { mind::println!("{} NO SPI CONTROLLER IN SLOT_DEV0 OR NO GPIO BLOCK IN SLOT_DEV1", TAG); return; }
    let (Ok(ssi_regs), Ok(gpio_regs)) = (Mmio::map(SLOT_DEV0), Mmio::map(SLOT_DEV1)) else { mind::println!("{} ITS REGISTERS NOT MAPPED", TAG); return };
    let observe = option_env!("MIND_POCO_SCAN_BENCH") == Some("sd-power8")
        && a.lv && a.cs == 65 && a.irq == 9 && gpio_regs.len() >= ssi::gpio_span(69);
    let mut step = 0;
    let gpio_bytes = gpio_regs.len();
    let gpio_span = ssi::gpio_span(a.cs).max(ssi::gpio_span(a.irq));
    if ssi_regs.len() < ssi::SPAN || gpio_regs.len() < gpio_span { mind::println!("{} ITS PAGES ARE {} AND {} BYTES, FEWER THAN {} AND {}", TAG, ssi_regs.len(), gpio_regs.len(), ssi::SPAN, gpio_span); return; }
    let (clock_hz, whence) = match a.clock_hz { Some(hz) => (hz, "FROM ITS ARGUMENT"), None => (args::DEFAULT_CLOCK_HZ, "ASSUMED: NO ARGUMENT") };
    let ssi = match Ssi::start(Regs { ssi: ssi_regs, gpio: gpio_regs }, clock_hz, a.spi_hz, a.cs) {
        Ok(ssi) => ssi,
        Err(ssi::Fault::Unclocked) => { mind::println!("{} THE SPI CONTROLLER READS AS ZERO: ITS CLOCKS ARE GATED (INIT'S TO OPEN)", TAG); return }
        Err(e) => { mind::println!("{} THE SPI CONTROLLER NOT STARTED: {:?}", TAG, e); return }
    };
    let mut ssi = ssi;
    ssi.input(a.irq);
    let irq_line = ssi.line(a.irq);
    mind::println!("{} SPI AT {} HZ ({} HZ IN, {}; DIVIDER {}), SELECT GPIO {}; THE PANEL'S INTERRUPT LINE (GPIO {}) READS {}",
        TAG, clock_hz / ssi.divider, clock_hz, whence, ssi.divider, a.cs, a.irq, irq_line as u8);
    let mut nvt = Nvt::new(Port(ssi), Sleep, a.swrst, a.rd_fast);
    let (map, id) = match nvt.eng_reset().and_then(|_| { mind::time::sleep(10); nvt.identify() }) {
        Ok(found) => found,
        Err(nvt::Fault::Unknown(id)) => { mind::println!("{} NO NOVATEK CHIP ANSWERED: TRIM ID {:02x?}", TAG, id); return }
        Err(e) => { mind::println!("{} THE CHIP NOT IDENTIFIED: {:?}", TAG, e); return }
    };
    mind::println!("{} NOVATEK {} (TRIM ID {:02x?}; HARDWARE CRC {}), ITS EVENT BUFFER AT {:#07x}", TAG, map.name, id, map.hw_crc, map.event_buf);
    let pinned = if a.lv { &args::FIRMWARE_LV } else { &args::FIRMWARE_STD };
    let (held, from) = match firmware(pinned) {
        Ok(found) => found,
        Err(e) => { mind::println!("{} NO FIRMWARE {} ({:?}): scripts/proprietary.sh PUTS IT UNDER data/firmware/novatek/; THE PANEL STAYS OFF", TAG, pinned.name, e); return }
    };
    let image = match fw::Image::parse(held.bytes(pinned.bytes), map.hw_crc) {
        Ok(image) => image,
        Err(e) => { mind::println!("{} {} NOT READ: {:?}", TAG, pinned.name, e); return }
    };
    mind::println!("{} {} {}: VERSION {:#04x}, {} PARTITIONS, {} BYTES TO WRITE{}", TAG, pinned.name, from, image.version, image.count, image.write_size, if image.cascade { ", CASCADED" } else { "" });
    let info = match start(&mut nvt, map, &image) {
        Ok(info) => info,
        Err(e) => { mind::println!("{} THE FIRMWARE DID NOT START: {:?}", TAG, e); return }
    };
    // The panel's resolution from its tree when the firmware's is none.
    let (x_max, y_max) = if info.x_max >= 2 && info.y_max >= 2 { (info.x_max, info.y_max) } else { (a.width, a.height) };
    let input = cap_info(SLOT_PRIV).0 == CAP_KIND_INPUT;
    mind::println!("{} POLLED EVERY {} MS, {}x{} POINTS ON THE SCREEN{}", TAG, POLL_MS, x_max, y_max, if input { "" } else { "; NO INPUT PRIVILEGE: TOUCHES ARE LOGGED, NONE GOES ON" });
    let mut pointer = Pointer::new(x_max, y_max, POINTER_SCALE);
    let sense = cap_info(mind::abi::SLOT_DISPLAY).0 == CAP_KIND_ENDPOINT;
    let mut turn = 0;
    let mut buffer = [0u8; report::BYTES];
    let (mut failed, mut bad, mut watchdog, mut touched, mut handshake) = (0u32, 0u32, 0u32, false, false);
    // Start the sampling clock after the touch firmware upload.
    let mut observer = option_env!("MIND_POCO_USB_ID").and_then(|selected| {
        usb_id::Observer::start(Some(selected), a.lv, a.cs, a.irq, gpio_bytes, mind::time::uptime_ms())
    });
    loop {
        mind::time::sleep(POLL_MS);
        if observe && step < ssi::PANEL_TIMES.len() {
            if let Some([dir, out, pin]) = nvt.spi.0.panel_lines(mind::time::uptime_ms(), &mut step) {
                mind::println!("{} PANEL ENP ENN RESET (BITS 0..2) DIR {} OUT {} PIN {}", TAG, dir, out, pin);
            }
        }
        if matches!(option_env!("MIND_POCO_USB_ID"), Some("gpio61")) {
            if let Some(observer) = observer.as_mut() {
                let now = mind::time::uptime_ms();
                if let Some(level) = observer.sample(now, &mut nvt.spi.0.bus) {
                    mind::println!("{} PASSIVE GPIO61 {:?} (USB ROLE UNCHANGED)", TAG, level);
                }
                if let Some(s) = observer.summary(now) {
                    mind::println!("{} PASSIVE GPIO61 {} {} MS LOW {} HIGH {} OUTPUT {} UNSTABLE {} GAPS {}",
                        TAG, if s.finished { "END" } else { "WINDOW" }, s.elapsed_ms, s.low, s.high, s.output, s.unstable, s.gaps);
                }
            }
        }
        if let Err(e) = nvt.read_here(map.event_buf, &mut buffer) {
            failed += 1;
            if failed.is_power_of_two() { mind::println!("{} A REPORT NOT READ: {:?} ({} SO FAR)", TAG, e, failed); }
            continue;
        }
        let fingers = match report::parse(&buffer, x_max, y_max) {
            Report::Fingers(fingers, count) => { watchdog = 0; handshake = false; (fingers, count) }
            Report::Checksum(computed, read) => {
                bad += 1;
                if bad.is_power_of_two() { mind::println!("{} A REPORT'S CHECKSUM IS {:#04x}, NOT {:#04x}: DROPPED ({} SO FAR)", TAG, read, computed, bad); }
                continue;
            }
            Report::Handshake => { if !core::mem::replace(&mut handshake, true) { mind::println!("{} THE FIRMWARE REPORTS AN ESD EVENT (0x77)", TAG); } continue }
            Report::Watchdog => {
                watchdog += 1;
                if watchdog > WATCHDOG_REPORTS {
                    watchdog = 0;
                    mind::println!("{} THE FIRMWARE'S WATCHDOG REPORTS: WRITTEN AGAIN", TAG);
                    let again = nvt.bootloader_reset().and_then(|_| { mind::time::sleep(50); start(&mut nvt, map, &image) });
                    if let Err(e) = again { mind::println!("{} THE FIRMWARE DID NOT START AGAIN: {:?}", TAG, e); return; }
                }
                continue;
            }
        };
        let (list, count) = fingers;
        // Keep one transform through a gesture, querying the compositor on the next contact.
        if sense && count > 0 && !pointer.down() {
            if let Ok(rotation) = mind::idl::wire::with_timeout(120, || mind::idl::display::orientation(Endpoint(mind::abi::SLOT_DISPLAY))) {
                turn = rotation as u8;
            } else { continue; }
        }
        pointer.feed(&list[..count], &mut |m| {
            let (x, y) = panel_turn::touch(turn, POINTER_SCALE, POINTER_SCALE, m.x, m.y);
            if !touched { touched = true; mind::println!("{} THE FIRST TOUCH: ({}, {}) OF {}x{}, THE POINTER AT ({}, {}) OF {} (THE NEXT NOT LOGGED)", TAG, list[0].x, list[0].y, x_max, y_max, x, y, POINTER_SCALE); }
            if input { let word = pointer_absolute(if m.pressed { POINTER_LEFT } else { 0 }, x, y, 0); let _ = input_key(word, word, false); }
        });
    }
}
