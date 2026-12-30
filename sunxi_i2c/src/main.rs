#![no_std]
#![no_main]
// Ring 3 service that owns one Allwinner TWI (100004-MOB-0006; init's binding: 100004-KRN-0366): the H5's TWI0 on the
// header, the Zero 3's R_I2C, and any TWI of the same layout init binds. It serves idl/i2c.wit 1.0 to clients init
// badges; each badge allows one bus, an address range and an access (common/sunxi_i2c_clients.rs), and a request
// outside them is refused before any register is touched. SLOT_DEV0: the controller's page; init opens its clock,
// reset and pins. Polled: no line. Arguments: the node's compatible string, `reg=` its address, and `scan` to probe the
// bus once at start.
use mind::abi::{BootInfo, CAP_KIND_MMIO, SLOT_DEV0};
use mind::dev::{cap_info, Mmio};
use mind::idl::{i2c, wire};
use mind::ipc::Endpoint;

#[path = "../../common/sunxi_i2c_clients.rs"]
mod sunxi_i2c_clients;
mod a733;
mod serve;
mod twi;

use twi::{Twi, MAX};

const TAG: &str = "[SUNXI_I2C]";
/// The TWIs this service drives, by the node's first compatible string.
const TWIS: [&str; 3] = ["allwinner,sun6i-a31-i2c", "allwinner,sun50i-h616-i2c", "allwinner,sun8i-v536-i2c"];
const HZ: u32 = 100_000;
const RECEIVED: usize = 9;

struct Regs(Mmio);
impl twi::Regs for Regs {
    fn read(&mut self, offset: usize) -> u32 { if offset + 4 <= self.0.len() { self.0.read32(offset) } else { 0 } }
    fn write(&mut self, offset: usize, value: u32) { if offset + 4 <= self.0.len() { self.0.write32(offset, value) } }
    fn now_ns(&mut self) -> u64 { mind::time::monotonic_ns() }
}

fn error(e: serve::Error) -> i2c::Error {
    use serve::Error as E;
    match e { E::Denied => i2c::Error::Denied, E::Invalid => i2c::Error::Invalid, E::AddressNack => i2c::Error::AddressNack, E::DataNack => i2c::Error::DataNack, E::Arbitration => i2c::Error::Arbitration, E::Timeout => i2c::Error::Timeout, E::Bus => i2c::Error::Bus }
}

fn hex(word: &str) -> Option<u64> { u64::from_str_radix(word.trim_start_matches("0x"), 16).ok() }
fn level(high: bool) -> &'static str { if high { "HIGH" } else { "LOW" } }

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("sunxi_i2c — the service that owns an Allwinner I2C controller (TWI): each client reaches only the addresses its badge allows, over idl/i2c.wit.\nUsage: started by init with the node's compatible string, reg=<address>, and scan to probe the bus once.");
    let args = mind::process::args_str();
    let compatible = args.split_whitespace().find(|w| w.contains(',')).unwrap_or("");
    let rtc = compatible == a733::COMPATIBLE;
    if !rtc && !TWIS.contains(&compatible) { mind::println!("{} {} IS NO TWI THIS SERVICE DRIVES: NOT DRIVEN", TAG, if compatible.is_empty() { "NO COMPATIBLE STRING" } else { compatible }); return; }
    let Some(base) = args.split_whitespace().find_map(|w| w.strip_prefix("reg=")).and_then(hex) else { mind::println!("{} INIT NAMED NO reg=: NOT DRIVEN", TAG); return };
    let scan = args.split_whitespace().any(|w| w == "scan");
    // The A733's buses, and what each serves.
    let a733_bus = match base {
        sunxi_i2c_clients::A733_R_TWI2 => Some("R_TWI2, RTC SNAPSHOTS ONLY"),
        sunxi_i2c_clients::A733_S_TWI0 => Some("S_TWI0, THE AXP8191'S RAIL READS AND THE CODEC'S RAIL ON ONLY"),
        sunxi_i2c_clients::A733_TWI7 => Some("TWI7, THE ES8389'S REGISTERS ONLY"),
        _ => None,
    };
    if rtc != a733_bus.is_some() || (rtc && scan) {
        mind::println!("{} AN A733 TWI (R_TWI2, S_TWI0, TWI7) REQUIRES ITS EXACT PROFILE AND NO SCAN", TAG);
        return;
    }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { mind::println!("{} NO REGISTERS IN SLOT_DEV0", TAG); return; }
    let Ok(registers) = Mmio::map(SLOT_DEV0) else { mind::println!("{} ITS REGISTERS NOT MAPPED", TAG); return };
    if let Some(what) = a733_bus {
        if registers.len() < a733::SPAN { mind::println!("{} SHORT A733 TWI MAPPING", TAG); return; }
        mind::println!("{} A733 {} AT {:#x}, {} HZ, POLLED", TAG, what, base, a733::HZ);
        let report = |fault, [control, bus, fifo, events, status]: [u32; 5]| {
            mind::println!("{} A733 TWI {:?} CTRL {:08X} BUS {:08X} FIFO {:08X} EVENTS {:08X} STAT {:02X}",
                TAG, fault, control, bus, fifo, events, status);
        };
        return serve_requests(a733::Controller(Regs(registers), Some(report)), base, a733::HZ);
    }
    let at = (base & 0xFFF) as usize;
    if at + twi::SPAN > registers.len() { mind::println!("{} {:#x} LIES PAST THE {} BYTES LENT: NOT DRIVEN", TAG, base, registers.len()); return; }
    let mut regs = Regs(registers);
    // What the firmware left, before the reset: the status, the clock divider and the lines.
    let found = { use twi::Regs as _; (regs.read(at + twi::STAT), regs.read(at + twi::CCR), regs.read(at + twi::LCR)) };
    let mut bus = Twi::new(regs, at, HZ);
    let (sda, scl) = bus.lines();
    let status = bus.status();
    mind::println!("{} {} AT {:#x}: FOUND STATUS {:#04x} CCR {:#04x} LCR {:#04x}; RESET TO {} HZ OF A {} HZ INPUT: STATUS {:#04x}, SDA {}, SCL {}; POLLED; SERVING i2c.wit 1.0 BY BADGE",
        TAG, compatible, base, found.0 & 0xFF, found.1 & 0x7F, found.2 & 0x3F, bus.hz, twi::INPUT_HZ, status, level(sda), level(scl));
    if status != twi::ST_IDLE { mind::println!("{} THE CONTROLLER IS NOT IDLE AFTER ITS RESET ({:#04x}): ITS CLOCK GATED OR ITS RESET HELD?", TAG, status); }
    if scan {
        let mut answered = [0u8; 112];
        let started = mind::time::monotonic_ns();
        let (count, fault) = serve::scan(&mut bus, &mut answered);
        let us = (mind::time::monotonic_ns() - started) / 1000;
        let mut list = mind::util::FixedBuf::<512>::new();
        for a in &answered[..count] { let _ = core::fmt::Write::write_fmt(&mut list, format_args!(" {:#04x}", a)); }
        match fault {
            None if count == 0 => mind::println!("{} SCAN OF {:#x}, 0x08-0x77 AS I2CDETECT'S DEFAULT, IN {} US: NO DEVICE ANSWERED", TAG, base, us),
            None => mind::println!("{} SCAN OF {:#x}, 0x08-0x77 AS I2CDETECT'S DEFAULT, IN {} US: {} ANSWERED:{}", TAG, base, us, count, list.as_str()),
            Some((address, f)) => mind::println!("{} SCAN OF {:#x} STOPPED AT {:#04x} AFTER {} US: {:?}; ANSWERED BEFORE IT:{}", TAG, base, address, us, f, if count == 0 { " NONE" } else { list.as_str() }),
        }
    }
    let hz = bus.hz;
    serve_requests(bus, base, hz)
}

fn serve_requests(mut bus: impl serve::Engine, base: u64, hz: u32) {
    let mut refused = 0u32;
    let mut scratch = [0u8; i2c::REQUEST_MAX];
    loop {
        // Requests are checked against idl/i2c.wit before they are served (MC-2.4), then against the badge.
        let Ok(request) = Endpoint::SERVICE.recv(RECEIVED) else { continue };
        let badge = request.badge;
        let _ = match i2c::decode(&request, RECEIVED, &mut scratch) {
            Ok((i2c::Request::Info, call)) => match sunxi_i2c_clients::grant(badge).filter(|g| g.bus == base) {
                Some(g) => i2c::reply_info(call, Ok(&i2c::Bus { base, hz, first: g.first, last: g.last, write: g.access == sunxi_i2c_clients::Access::ReadWrite })),
                None => i2c::reply_info(call, Err(i2c::Error::Denied)),
            },
            Ok((i2c::Request::Transfer { address, write, read }, call)) => {
                let mut out = [0u8; MAX];
                let result = serve::transfer(&mut bus, base, badge, address, write, read as usize, &mut out);
                if result == Err(serve::Error::Denied) {
                    refused += 1;
                    if refused.is_power_of_two() { mind::println!("{} A TRANSFER TO {:#04x} ({} WRITTEN, {} READ) REFUSED TO PID {} (BADGE {}): NOT ITS ADDRESS OR ACCESS ({} REFUSED SO FAR)", TAG, address, write.len(), read, request.sender, badge, refused); }
                }
                match result { Ok(n) => i2c::reply_transfer(call, Ok(&out[..n])), Err(e) => i2c::reply_transfer(call, Err(error(e))) }
            }
            Err(reason) if request.is_call => wire::reject(reason),
            Err(_) => Ok(()),
        };
    }
}
