#![no_std]
#![no_main]
//! Test-only console program (QEMU `isolation` suite, 000-KRN-0492): a call's page is kept for the thread's next call. It
//! calls two servers, workers of its own, in turn through the generated clients' `wire`. Each says how many bytes it found
//! past the request, writes over the page to its end, and keeps its mapping after the call; while the page is lent to the
//! other it says how many bytes that mapping still reads. Both counts have to be 0. Never packaged into the normal OS.
use mind::abi::*;
use mind::idl::wire;
use mind::ipc::{self, Endpoint, Message};
use mind::mem::Mapping;
use mind::process;

mind::request!(REQUEST_CONSOLE);

// A worker's slots: the endpoint it serves, the program's own as a worker may make none, and the buffer of the call it serves.
const SERVED: usize = 10;
const BUFFER: usize = 11;
const ROUNDS: usize = 500;
const SECRET: usize = 600;

// Read as they stand: another task may change them.
fn not_zero(mapping: &Mapping, from: usize) -> usize {
    (from..mapping.len()).filter(|&at| unsafe { mapping.as_ptr::<u8>().add(at).read_volatile() } != 0).count()
}

fn serve() -> Option<()> {
    let mut kept: Option<Mapping> = None;
    loop {
        let asked = Endpoint(SERVED).recv(BUFFER).ok()?;
        let count = if asked.cap_received {
            let mut lent = Mapping::new(BUFFER).ok()?;
            let count = not_zero(&lent, asked.data[0] >> 16);
            lent.as_mut_slice().fill(0xEE);
            kept = Some(lent);
            ipc::drop_cap(BUFFER).ok()?;
            count
        } else { kept.as_ref().map_or(usize::MAX, |mapping| not_zero(mapping, 0)) };
        ipc::reply(&Message::new(count, 0)).ok()?;
    }
}

fn check() -> Option<(usize, usize, usize)> {
    let servers = [Endpoint::create().ok()?, Endpoint::create().ok()?];
    for server in &servers { process::start_worker(0, 0, &[process::grant(SERVED, server.0, u8::MAX)]).ok()?; }
    let (mut same, mut found, mut read, mut last) = (0, 0, 0, 0);
    for round in 0..ROUNDS {
        let (this, other) = (servers[round % 2], servers[(round + 1) % 2]);
        // A long request, then a short one: what is left of the long one would lie past the short one.
        let length = if round % 2 == 0 { SECRET } else { 8 };
        let mut buffer = wire::buffer(4096).ok()?;
        let address = buffer.as_slice().as_ptr() as usize;
        same += (address == last) as usize; last = address;
        buffer.as_mut_slice()[..length].fill(0x5A);
        found += wire::call_buffer(this, 1, &buffer, length).ok()?[0];
        // The page holds this call's bytes still: the other server's mapping, of the call before, must not show them.
        if round > 0 { read += other.call(&Message::new(0, 0), 0).ok()?.data[0]; }
    }
    Some((same, found, read))
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    if process::worker().is_some() { let _ = serve(); process::exit_with(3) }
    match check() {
        Some((same, found, read)) => mind::println!("KEPT PAGE: {} CALLS, {} IN THE PAGE OF THE ONE BEFORE; {} BYTES FOUND PAST A REQUEST, {} READ OF ANOTHER SERVER'S CALL", ROUNDS, same, found, read),
        None => mind::println!("KEPT PAGE: THE CHECK DID NOT RUN"),
    }
}
