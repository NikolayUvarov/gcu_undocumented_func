#![no_std]
#![no_main]
// Ring 3 reader of the Orange Pi Zero 3's SPI NOR flash (100004-MOB-0035), reads only: at start it reads the chip's JEDEC
// ID, SFDP header and status, and its first sectors, and logs them with their SHA-256. SLOT_DEV0: sunxi_spi's client,
// badged for chip select 0 of SPI0 with a flash-read access, so the bus itself refuses any program, erase or
// write-enable command (common/sunxi_spi_clients.rs). Argument: the chip's compatible string.
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_DEV0};
use mind::dev::cap_info;
use mind::idl::spi;
use mind::ipc::Endpoint;

mod nor;

const TAG: &str = "[SPI_NOR]";
const COMPATIBLE: &str = "jedec,spi-nor";
/// The bytes read at start: the first four 4 KiB sectors, where U-Boot's SPL would sit on a flash it boots from.
const FIRST: usize = 16 * 1024;

#[derive(Debug)]
#[allow(dead_code)]
enum Fault { Bus(spi::Error), Call, Short }

struct Client;
impl nor::Bus for Client {
    type Error = Fault;
    fn transfer(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
        match spi::transfer(Endpoint(SLOT_DEV0), write, read.len() as u16, read) {
            Ok(Ok(n)) if n == read.len() => Ok(()),
            Ok(Ok(_)) => Err(Fault::Short),
            Ok(Err(e)) => Err(Fault::Bus(e)),
            Err(_) => Err(Fault::Call),
        }
    }
}

// Waits for ever: a reader that ended would be started again by init.
fn idle() -> ! { loop { mind::time::sleep(3_600_000); } }

struct Hex<'a>(&'a [u8]);
impl core::fmt::Display for Hex<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result { for b in self.0 { write!(f, "{:02x}", b)?; } Ok(()) }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("spi_nor — reader of a board's SPI NOR flash, reads only: its JEDEC ID, SFDP header, status and first sectors logged at start.\nUsage: started by init with the chip's compatible string and an SPI client in SLOT_DEV0.");
    let compatible = mind::process::args_str().split_whitespace().find(|w| w.contains(',')).unwrap_or("");
    if compatible != COMPATIBLE { mind::println!("{} {} IS NO FLASH THIS READER KNOWS: NOT READ", TAG, if compatible.is_empty() { "NO COMPATIBLE STRING" } else { compatible }); return; }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_ENDPOINT { mind::println!("{} NO CLIENT OF THE SPI BUS IN SLOT_DEV0", TAG); return; }
    match spi::info(Endpoint(SLOT_DEV0)) {
        Ok(Ok(b)) => mind::println!("{} ON THE SPI BUS AT {:#x}, {} HZ: CHIP SELECT {}, {}", TAG, b.base, b.hz, b.chip_select, if b.any { "ANY TRANSFER" } else { "A FLASH'S READS ONLY" }),
        other => { mind::println!("{} THE SPI BUS REFUSED ITS INFO ({:?}): NOT READ", TAG, other.map(|r| r.err())); return }
    }
    let started = mind::time::monotonic_ns();
    let id = match nor::jedec(&mut Client) { Ok(id) => id, Err(e) => { mind::println!("{} JEDEC ID NOT READ: {:?}", TAG, e); idle() } };
    let size = nor::capacity(id);
    mind::println!("{} JEDEC ID {:02x} {:02x} {:02x}: {}, {} MIB", TAG, id[0], id[1], id[2], nor::maker(id[0]).unwrap_or("AN UNKNOWN MAKER"),
        match size { Some(s) => s / (1024 * 1024), None => 0 });
    if id == [0, 0, 0] || id == [0xFF, 0xFF, 0xFF] { mind::println!("{} NO CHIP ANSWERED (THE ID READS ALL {}): NOTHING MORE READ", TAG, if id[0] == 0 { "ZEROS" } else { "ONES" }); idle(); }
    match nor::sfdp(&mut Client) {
        Ok(h) if &h[..4] == b"SFDP" => mind::println!("{} SFDP {}.{}, {} PARAMETER HEADERS", TAG, h[5], h[4], h[6] as u32 + 1),
        Ok(h) => mind::println!("{} NO SFDP HEADER (READ {})", TAG, Hex(&h)),
        Err(e) => mind::println!("{} SFDP NOT READ: {:?}", TAG, e),
    }
    match nor::status(&mut Client) { Ok(s) => mind::println!("{} STATUS {:#04x}{}", TAG, s, if s & 1 != 0 { " (BUSY)" } else { "" }), Err(e) => mind::println!("{} STATUS NOT READ: {:?}", TAG, e) }
    let Some(mut first) = mind::mem::Pages::new(FIRST) else { mind::println!("{} NO MEMORY FOR ITS FIRST SECTORS", TAG); idle() };
    let bytes = &mut first.as_mut_slice()[..FIRST];
    match nor::read(&mut Client, 0, bytes) {
        Ok(()) => {
            let us = (mind::time::monotonic_ns() - started) / 1000;
            let digest = mind::sha256::digest(bytes);
            let blank = bytes.iter().all(|&b| b == 0xFF);
            mind::println!("{} ITS FIRST {} KIB READ IN {} US (FROM THE JEDEC ID ON): SHA-256 {}; FIRST 16 BYTES {}{}", TAG, FIRST / 1024, us, Hex(&digest), Hex(&bytes[..16]), if blank { "; ALL ERASED (0xFF)" } else { "" });
        }
        Err(e) => mind::println!("{} ITS FIRST SECTORS NOT READ: {:?}", TAG, e),
    }
    // Nothing more to do, and the chip is never written; it stays, idle, so that init does not start it again.
    idle()
}
