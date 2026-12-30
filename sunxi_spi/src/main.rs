#![no_std]
#![no_main]
// Ring 3 service that owns one Allwinner SPI controller (100004-MOB-0035): the Zero 3's SPI0, and any controller of the
// same layout init binds. It serves idl/spi.wit 1.0 to clients init badges; each badge names one bus, one chip select
// and an access (common/sunxi_spi_clients.rs), and a request outside them is refused before any register is touched.
// SLOT_DEV0: the controller's page; init opens its clocks, reset and pins. Polled: no line. Arguments: the node's
// compatible string and `reg=` its address.
use mind::abi::{BootInfo, CAP_KIND_MMIO, SLOT_DEV0};
use mind::dev::{cap_info, Mmio};
use mind::idl::{spi as idl, wire};
use mind::ipc::Endpoint;

#[path = "../../common/sunxi_spi_clients.rs"]
mod sunxi_spi_clients;
mod serve;
mod spi;

use spi::Spi;

const TAG: &str = "[SUNXI_SPI]";
/// The controllers this service drives, by the node's first compatible string.
const CONTROLLERS: [&str; 2] = ["allwinner,sun8i-h3-spi", "allwinner,sun50i-h616-spi"];
/// 1 MHz: slow enough for any chip on the header's wires; the NOR reads its first sectors in a fraction of a second.
const HZ: u32 = 1_000_000;
const RECEIVED: usize = 9;

struct Regs(Mmio);
impl spi::Regs for Regs {
    fn read(&mut self, offset: usize) -> u32 { if offset + 4 <= self.0.len() { self.0.read32(offset) } else { 0 } }
    fn write(&mut self, offset: usize, value: u32) { if offset + 4 <= self.0.len() { self.0.write32(offset, value) } }
    fn read8(&mut self, offset: usize) -> u8 { if offset < self.0.len() { self.0.read8(offset) } else { 0 } }
    fn write8(&mut self, offset: usize, value: u8) { if offset < self.0.len() { self.0.write8(offset, value) } }
    fn now_ns(&mut self) -> u64 { mind::time::monotonic_ns() }
}

fn error(e: serve::Error) -> idl::Error {
    match e { serve::Error::Denied => idl::Error::Denied, serve::Error::Invalid => idl::Error::Invalid, serve::Error::Timeout => idl::Error::Timeout, serve::Error::Bus => idl::Error::Bus }
}

fn hex(word: &str) -> Option<u64> { u64::from_str_radix(word.trim_start_matches("0x"), 16).ok() }

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("sunxi_spi — the service that owns an Allwinner SPI controller: each client reaches only its chip select, and only what its badge allows it to send, over idl/spi.wit.\nUsage: started by init with the node's compatible string and reg=<address>.");
    let args = mind::process::args_str();
    let compatible = args.split_whitespace().find(|w| w.contains(',')).unwrap_or("");
    if !CONTROLLERS.contains(&compatible) { mind::println!("{} {} IS NO SPI CONTROLLER THIS SERVICE DRIVES: NOT DRIVEN", TAG, if compatible.is_empty() { "NO COMPATIBLE STRING" } else { compatible }); return; }
    let Some(base) = args.split_whitespace().find_map(|w| w.strip_prefix("reg=")).and_then(hex) else { mind::println!("{} INIT NAMED NO reg=: NOT DRIVEN", TAG); return };
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { mind::println!("{} NO REGISTERS IN SLOT_DEV0", TAG); return; }
    let Ok(registers) = Mmio::map(SLOT_DEV0) else { mind::println!("{} ITS REGISTERS NOT MAPPED", TAG); return };
    let at = (base & 0xFFF) as usize;
    if at + spi::SPAN > registers.len() { mind::println!("{} {:#x} LIES PAST THE {} BYTES LENT: NOT DRIVEN", TAG, base, registers.len()); return; }
    let mut regs = Regs(registers);
    // What the firmware left, before the reset.
    let found = { use spi::Regs as _; (regs.read(at + spi::GCR), regs.read(at + spi::TCR), regs.read(at + spi::CCR)) };
    let mut bus = Spi::new(regs, at, HZ);
    let gcr = { use spi::Regs as _; let at = bus.at; bus.regs.read(at + spi::GCR) };
    mind::println!("{} {} AT {:#x}: FOUND GCR {:#010x} TCR {:#010x} CCR {:#06x}; RESET TO {} HZ OF A {} HZ MODULE CLOCK, MODE 0, GCR {:#010x}; POLLED; SERVING spi.wit 1.0 BY BADGE",
        TAG, compatible, base, found.0, found.1, found.2, bus.hz, spi::INPUT_HZ, gcr);
    if gcr & (spi::GCR_EN | spi::GCR_MASTER) != spi::GCR_EN | spi::GCR_MASTER { mind::println!("{} THE CONTROLLER DID NOT TAKE ITS SETTING: ITS CLOCK GATED OR ITS RESET HELD?", TAG); }
    let mut refused = 0u32;
    let mut scratch = [0u8; idl::REQUEST_MAX];
    let mut out = [0u8; serve::READ_MAX];
    loop {
        // Requests are checked against idl/spi.wit before they are served (MC-2.4), then against the badge.
        let Ok(request) = Endpoint::SERVICE.recv(RECEIVED) else { continue };
        let badge = request.badge;
        let _ = match idl::decode(&request, RECEIVED, &mut scratch) {
            Ok((idl::Request::Info, call)) => match sunxi_spi_clients::grant(badge).filter(|g| g.bus == base) {
                Some(g) => idl::reply_info(call, Ok(&idl::Bus { base, hz: bus.hz, chip_select: g.cs, any: g.access == sunxi_spi_clients::Access::Any })),
                None => idl::reply_info(call, Err(idl::Error::Denied)),
            },
            Ok((idl::Request::Transfer { write, read }, call)) => {
                let result = serve::transfer(&mut bus, base, badge, write, read as usize, &mut out);
                if result == Err(serve::Error::Denied) {
                    refused += 1;
                    if refused.is_power_of_two() { mind::println!("{} A TRANSFER BEGINNING {:#04x} ({} WRITTEN, {} READ) REFUSED TO PID {} (BADGE {}): NOT ITS ACCESS ({} REFUSED SO FAR)", TAG, write.first().copied().unwrap_or(0), write.len(), read, request.sender, badge, refused); }
                }
                match result { Ok(n) => idl::reply_transfer(call, Ok(&out[..n])), Err(e) => idl::reply_transfer(call, Err(error(e))) }
            }
            Err(reason) if request.is_call => wire::reject(reason),
            Err(_) => Ok(()),
        };
    }
}
