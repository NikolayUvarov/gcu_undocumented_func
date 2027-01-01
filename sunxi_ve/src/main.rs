#![no_std]
#![no_main]
// The A733's video engine as a decoder of JPEG pictures (205-DRV-0186): init has powered, reset and clocked it and lends
// the decoder's page, its line (SPI 49) and a pool below 4 GiB. It serves idl/picture.wit to the badge init gave its
// client (serve.rs); engine.rs has the registers. The engine reads and writes the addresses it is given, as the firmware
// left its IOMMU: the service gives it the pool's alone, and is in the TCB for memory.
use mind::abi::{BootInfo, CAP_KIND_DMA, CAP_KIND_IRQ, CAP_KIND_MEMORY, CAP_KIND_MMIO, CAP_READ, CAP_WRITE, SLOT_DEV0, SLOT_IRQ, SLOT_MEM};
use mind::dev::{cap_info, Dma, Irq, Mmio};
use mind::idl::picture as idl;
use mind::ipc::Endpoint;
use mind::mem::Mapping;
mod engine;
mod serve;
#[path = "../../usb_host/src/words.rs"]
mod words;

const RECEIVED_CAP: usize = 9;
const _: () = assert!(mind::nodes::PICTURE_POOL_BYTES >= serve::POOL_BYTES);
const SAID: u32 = 8; // refusals and damaged pictures logged, the first of a run of the service

// The line is bound to an endpoint of the service's own, so a wait for it never takes a client's request; without a line a
// wait is a 1 ms sleep.
struct Engine { regs: Mmio, pool: Dma, irq: Option<(Irq, Endpoint)>, fired: bool }
impl engine::Registers for Engine {
    fn read(&mut self, offset: usize) -> u32 { self.regs.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.regs.write32(offset, value) }
    fn write_byte(&mut self, offset: usize, value: u8) { self.regs.write8(offset, value) }
}
impl serve::Device for Engine {
    fn now_ns(&mut self) -> u64 { mind::time::monotonic_ns() }
    fn wait_event(&mut self, ms: u32) {
        match &self.irq {
            Some((_, line)) => { if let Ok(r) = line.recv_timeout(0, ms.max(1)) { self.fired |= r.irq.is_some(); } }
            None => { let _ = mind::time::sleep(1); }
        }
    }
    fn acknowledge(&mut self) { if core::mem::take(&mut self.fired) { if let Some((irq, _)) = &self.irq { let _ = irq.ack(); } } }
    // The pool is mapped cached (205-KRN-0476), as reading a picture uncached took longer than decoding it. The kernel
    // refuses only a range past the pool, which would be this service's own error.
    fn to_device(&mut self, offset: usize, len: usize) { self.pool.to_device(offset, len).expect("within the pool"); }
    fn from_device(&mut self, offset: usize, len: usize) { self.pool.from_device(offset, len).expect("within the pool"); }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let args = mind::process::args_str();
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO || cap_info(SLOT_MEM).0 != CAP_KIND_DMA { mind::println!("[VE] NO REGISTERS OR POOL GRANTED"); return; }
    let (Ok(regs), Ok(mut pool)) = (Mmio::map(SLOT_DEV0), Dma::map_cached(SLOT_MEM)) else { mind::println!("[VE] REGISTERS OR POOL NOT MAPPED"); return };
    let irq = (cap_info(SLOT_IRQ).0 == CAP_KIND_IRQ).then_some(Irq(SLOT_IRQ))
        .and_then(|i| Endpoint::create().ok().filter(|e| i.bind(Endpoint(e.0)).is_ok()).map(|e| (i, e)));
    let (base, len) = (pool.physical(0), pool.len());
    let Some(device) = u32::try_from(base).ok().filter(|_| len >= serve::POOL_BYTES && base + len as u64 <= 1 << 32) else {
        mind::println!("[VE] A POOL OF {} BYTES AT {:#X}: {} BELOW 4 GIB ARE NEEDED", len, base, serve::POOL_BYTES);
        return;
    };
    let line = irq.is_some();
    let shared = serve::Pool { at: pool.bytes(0, len).as_mut_ptr(), device };
    let mut dev = Engine { regs, pool, irq, fired: false };
    // `client=N`: the badge init gave the one client; without it every call is denied.
    let client = args.split_ascii_whitespace().find_map(|w| w.strip_prefix("client=")).and_then(|v| v.parse::<u64>().ok());
    let words = engine::IDENTITY.map(|(offset, _)| engine::Registers::read(&mut dev, offset));
    let mut service = serve::Service::new(&mut dev, client);
    mind::println!("[VE] VERSION WORDS {:#010X} {:#010X}, POOL {:#X} ({} KIB), {}: SERVING mind:picture 2.0 TO BADGE {:?}, {}", words[0], words[1], base, len / 1024,
        if line { "LINE BOUND" } else { "POLLED" }, client, if service.ready() { "READY" } else { "UNAVAILABLE" });
    serve(&mut dev, &mut service, shared)
}

fn error(e: serve::Error) -> idl::Error {
    match e {
        serve::Error::Malformed => idl::Error::Malformed, serve::Error::Unsupported => idl::Error::Unsupported, serve::Error::Damaged => idl::Error::Damaged,
        serve::Error::NotFound => idl::Error::NotFound, serve::Error::Unavailable => idl::Error::Unavailable, serve::Error::Busy => idl::Error::Busy, serve::Error::Denied => idl::Error::Denied,
    }
}

// `bytes` of the memory a client lends in `slot`, mapped for this call: no larger than the largest picture's pixels, with
// the right to write where the service writes. A lender that takes it back meanwhile leaves the service reading zeros
// (000-KRN-0152).
fn lent(slot: usize, bytes: usize, writable: bool) -> Result<Mapping, serve::Error> {
    let (kind, rights, size) = cap_info(slot);
    let needed = if writable { CAP_READ | CAP_WRITE } else { CAP_READ } as usize;
    if kind != CAP_KIND_MEMORY || rights & needed != needed || size > serve::LARGEST_SIDE * serve::LARGEST_SIDE * 4 || size < bytes || bytes == 0 { return Err(serve::Error::Malformed); }
    Mapping::new(slot).map_err(|_| serve::Error::Malformed)
}

// Requests are checked against idl/picture.wit before they are served (MC-2.4), and only the served client's lent memory is
// mapped.
fn serve(dev: &mut Engine, service: &mut serve::Service, pool: serve::Pool) -> ! {
    let (mut said, mut shown) = (0, false);
    loop {
        let Ok(request) = Endpoint::SERVICE.recv(RECEIVED_CAP) else { let _ = mind::time::sleep(10); continue };
        let badge = request.badge as u64;
        service.why = "";
        let failed = match idl::decode(&request, RECEIVED_CAP) {
            Ok((idl::Request::Limits, call)) => {
                let limits = service.serves(badge).map(|()| idl::Limits { width: engine::MAX_WIDTH as u16, height: engine::MAX_HEIGHT as u16, bytes: serve::INPUT as u32 }).map_err(error);
                let _ = idl::reply_limits(call, limits.as_ref().map_err(|e| *e));
                None
            }
            Ok((idl::Request::Start { bytes, keep, data }, call)) => {
                let started = service.serves(badge).and_then(|()| lent(data, bytes as usize, false)).and_then(|m| service.start(badge, dev, pool, keep, &m.as_slice()[..bytes as usize]));
                let _ = idl::reply_start(call, started.map_err(error));
                started.err().filter(|e| *e != serve::Error::Busy)
            }
            Ok((idl::Request::Take { number, width, height, pixels }, call)) => {
                let (w, h) = (width as usize, height as usize);
                let taken = service.serves(badge).and_then(|()| lent(pixels, w * h * 4, true)).and_then(|mut m| {
                    // Mapped on a page's boundary, and as many bytes as asked for.
                    let out = unsafe { core::slice::from_raw_parts_mut(m.as_mut_slice().as_mut_ptr().cast::<u32>(), w * h) };
                    service.take(badge, dev, pool, number, w, h, out)
                });
                let _ = idl::reply_take(call, taken.map_err(error));
                if let (Ok(micros), false) = (taken, shown) { shown = true; mind::println!("[VE] THE FIRST PICTURE DECODED IN {} US, GIVEN AT {}X{}", micros, w, h); }
                taken.err()
            }
            Ok((idl::Request::Status, call)) => {
                let c = service.counts;
                // The status is the served client's too.
                let status = if service.serves(badge).is_ok() { idl::Status { decoded: c.decoded, damaged: c.damaged, refused: c.refused, resets: c.resets, engine_micros: c.micros } } else { idl::Status::default() };
                let _ = idl::reply_status(call, &status);
                None
            }
            Err(reason) => { if request.is_call { let _ = mind::idl::wire::reject(reason); } None }
        };
        if let Some(e) = failed.filter(|_| said < SAID) {
            said += 1;
            mind::println!("[VE] {:?}: {} ({} DECODED, {} DAMAGED, {} REFUSED, {} RESETS){}", e, service.why, service.counts.decoded, service.counts.damaged, service.counts.refused, service.counts.resets,
                if said == SAID { "; NO MORE ARE SAID" } else { "" });
        }
    }
}
