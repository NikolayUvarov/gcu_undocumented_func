#![no_std]
#![no_main]
// The A733's NPU service (178-DRV-0154): init has powered, reset and clocked the VIP9000NANODI and lends its page, its
// line (SPI 65) and a pool below 4 GiB. The core runs behind page tables of the service's own (mmu.rs), which give it the
// job's part of that pool alone. With `test` it runs the board check (first.rs): the first job against the CPU, the
// probes and shapes, a forced timeout and the job again, then layers of real size (large.rs); then it holds the core reset
// and idle. No client interface yet: 178's accelerator contract is KRN's.
use mind::abi::{BootInfo, CAP_KIND_DMA, CAP_KIND_IRQ, CAP_KIND_MMIO, SLOT_DEV0, SLOT_IRQ, SLOT_MEM};
use mind::dev::{cap_info, Dma, Irq, Mmio};
use mind::ipc::Endpoint;
mod fe;
mod first;
mod job;
mod large;
mod mmu;
mod serve;
use mind::idl::npu as idl;

const RECEIVED_CAP: usize = 9;
const LOG_PACE_MS: usize = 25;
const TIMED_JOBS: usize = 20; // each way, for the line against polling
static mut SCRATCH: [u8; large::SCRATCH] = [0; large::SCRATCH]; // the weights of the layers of real size

// The line (SPI 65, 205-KRN-0398) is bound to an endpoint of the service's own, so a wait for it never takes a client's
// request; without a line, or with `polled` (the board check's comparison), a wait is a 1 ms sleep.
struct Npu { regs: Mmio, irq: Option<(Irq, Endpoint)>, fired: bool, polled: bool }
impl fe::Registers for Npu {
    fn read(&mut self, offset: usize) -> u32 { self.regs.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.regs.write32(offset, value) }
    fn delay_us(&mut self, us: u32) {
        let end = mind::time::monotonic_ns() + us as u64 * 1000;
        while mind::time::monotonic_ns() < end { core::hint::spin_loop(); }
    }
}
impl first::Device for Npu {
    fn now_ns(&mut self) -> u64 { mind::time::monotonic_ns() }
    fn wait_event(&mut self, ms: u32) {
        match &self.irq {
            Some((_, line)) if !self.polled => { if let Ok(r) = line.recv_timeout(0, ms.max(1)) { self.fired |= r.irq.is_some(); } }
            _ => { let _ = mind::time::sleep(1); }
        }
    }
    fn acknowledge(&mut self) { if core::mem::take(&mut self.fired) { if let Some((irq, _)) = &self.irq { let _ = irq.ack(); } } }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let args = mind::process::args_str();
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO || cap_info(SLOT_MEM).0 != CAP_KIND_DMA { mind::println!("[A733_NPU] NO REGISTERS OR POOL GRANTED"); idle(None); }
    let Ok(regs) = Mmio::map(SLOT_DEV0) else { mind::println!("[A733_NPU] REGISTERS NOT MAPPED"); idle(None) };
    let Ok(mut pool) = Dma::map(SLOT_MEM) else { mind::println!("[A733_NPU] POOL NOT MAPPED"); idle(None) };
    let irq = (cap_info(SLOT_IRQ).0 == CAP_KIND_IRQ).then_some(Irq(SLOT_IRQ))
        .and_then(|i| Endpoint::create().ok().filter(|e| i.bind(Endpoint(e.0)).is_ok()).map(|e| (i, e)));
    let base = pool.physical(0);
    mind::println!("[A733_NPU] {} PAGE {:#x} BYTES, POOL {:#x} ({} BYTES), {}", args, regs.len(), base, pool.len(), if irq.is_some() { "LINE BOUND" } else { "POLLED: NO LINE" });
    let mut npu = Npu { regs, irq, fired: false, polled: false };
    if args.split_ascii_whitespace().any(|w| w == "test") {
        let len = pool.len();
        // logd keeps 64 records a second from a sender and says how many it refused only at the next: one each 25 ms.
        let report = first::run(&mut npu, pool.bytes(0, len).as_mut_ptr(), len, base, |a| { mind::println!("[A733_NPU] {}", a); let _ = mind::time::sleep(LOG_PACE_MS); });
        // Submit to event with the line, then polled, the same job each way (205-KRN-0398's criterion 3).
        if npu.irq.is_some() {
            let mut times = [[0u64; 3]; 2];
            for (k, polled) in [false, true].into_iter().enumerate() {
                npu.polled = polled;
                times[k] = first::time_jobs(&mut npu, pool.bytes(0, len).as_mut_ptr(), base, TIMED_JOBS).unwrap_or_default();
            }
            npu.polled = false;
            mind::println!("[A733_NPU] SUBMIT TO EVENT, {} JOBS: LINE MIN {} MEDIAN {} MAX {} US; POLLED MIN {} MEDIAN {} MAX {} US", TIMED_JOBS,
                times[0][0] / 1000, times[0][1] / 1000, times[0][2] / 1000, times[1][0] / 1000, times[1][1] / 1000, times[1][2] / 1000);
        }
        // The layers of real size, where the pool holds them.
        let scratch = unsafe { &mut *core::ptr::addr_of_mut!(SCRATCH) };
        let sized = large::run(&mut npu, pool.bytes(0, len).as_mut_ptr(), len, base, scratch, |a| { mind::println!("[A733_NPU] {}", a); let _ = mind::time::sleep(LOG_PACE_MS); });
        let complete = sized.exact == sized.jobs && report.passed && report.confined == first::REACH_JOBS.len() as u32 && report.hang_reset && report.rerun_identical && report.shapes_passed == report.shapes && report.shapes > 0;
        mind::println!("[A733_NPU] TEST {}: FIRST JOB {}, SHAPES {}/{}, CONFINED {}/{}, TIMEOUT RESET {}, AFTER THE RESET {}", if complete { "COMPLETE" } else { "INCOMPLETE" },
            if report.passed { "PASS" } else if report.done { "FAIL" } else { "NOT DONE" }, report.shapes_passed, report.shapes, report.confined, first::REACH_JOBS.len(), report.hang_reset, report.rerun_identical);
    }
    // `client=N`: the badge init gave the one client (none on main yet, so every call is denied).
    let client = args.split_ascii_whitespace().find_map(|w| w.strip_prefix("client=")).and_then(|v| v.parse::<u64>().ok());
    let len = pool.len();
    serve(&mut npu, pool.bytes(0, len).as_mut_ptr(), len, base, client)
}

fn error(e: serve::Error) -> idl::Error {
    match e {
        serve::Error::Malformed => idl::Error::Malformed, serve::Error::TooLarge => idl::Error::TooLarge, serve::Error::NotFound => idl::Error::NotFound,
        serve::Error::Busy => idl::Error::Busy, serve::Error::Pending => idl::Error::Pending, serve::Error::Reset => idl::Error::Reset,
        serve::Error::Fault => idl::Error::Fault, serve::Error::Quarantined => idl::Error::Quarantined, serve::Error::Unavailable => idl::Error::Unavailable, serve::Error::Denied => idl::Error::Denied,
    }
}
fn layer(l: &idl::Layer) -> serve::Layer {
    let q = |q: &idl::Quant| job::Quant { scale: f32::from_bits(q.scale), zero: q.zero };
    serve::Layer { width: l.width, height: l.height, in_ch: l.in_channels, out_ch: l.out_channels, kernel: l.kernel, stride: l.stride, pad: l.pad, relu: l.relu,
        quant: [q(&l.input), q(&l.weight), q(&l.output)] }
}

// Serves idl/npu.wit 1.0, a draft under review (178-DRV-0154): requests are checked against it before they are served
// (MC-2.4); the line is acknowledged when it fires. Without a pool of the board check's size it serves nothing.
fn serve(npu: &mut Npu, pool: *mut u8, len: usize, base: u64, client: Option<u64>) -> ! {
    if len < first::POOL_BYTES { idle(npu.irq.take().map(|(i, _)| i)); }
    let mut service = serve::Service::new(npu, pool, base, client);
    mind::println!("[A733_NPU] SERVING mind:npu 1.0 TO BADGE {:?}: {}", client, if service.status().0 == first::IDENTITY.map(|(_, v)| v) { "READY" } else { "NOT THIS NPU" });
    let mut out = [0u8; serve::MAX_TENSOR];
    let (mut failures, mut served) = (0u32, 0u32);
    loop {
        // The eighth run's client got `Peer` before any request was decoded: each failed receive is logged (the first
        // eight), then the loop waits a moment, so a failing endpoint cannot spin.
        let request = match Endpoint::SERVICE.recv(RECEIVED_CAP) {
            Ok(r) => r,
            Err(e) => {
                failures += 1;
                if failures <= 8 { mind::println!("[A733_NPU] RECEIVE {} FAILED: {:?}", failures, e); }
                let _ = mind::time::sleep(10);
                continue;
            }
        };
        // The ninth run's client got Peer for each call the service had decoded and answered without an error: the first
        // eight requests are logged with their decoding and reply, after the reply (a log line is itself a call).
        served += 1;
        let (sender, badge, is_call, carried) = (request.sender, request.badge, request.is_call, request.cap_received);
        if request.irq.is_some() { continue; }
        // The seventh board run's client got an error from its first call when the service began to serve: each refused
        // request and each reply that fails is logged, to find which.
        let mut decoded = "REFUSED";
        let replied = match idl::decode(&request, RECEIVED_CAP) {
            Ok((idl::Request::Load { job }, call)) => { decoded = "LOAD";
                let layers: [serve::Layer; serve::MAX_LAYERS] = core::array::from_fn(|i| layer(&job.layers.as_slice().get(i).copied().unwrap_or_default()));
                let n = job.layers.len().min(serve::MAX_LAYERS);
                idl::reply_load(call, service.load(request.badge as u64, pool, base, &layers[..n], job.parameters.as_slice()).map_err(error))
            }
            Ok((idl::Request::Submit { input }, call)) => { decoded = "SUBMIT"; idl::reply_submit(call, service.submit(request.badge as u64, npu, pool, base, input.as_slice()).map_err(error)) }
            Ok((idl::Request::Wait { run, timeout_ms }, call)) => { decoded = "WAIT";
                let r = service.wait(request.badge as u64, npu, run, timeout_ms).map(|r| idl::Run { micros: r.micros, bytes: r.bytes }).map_err(error);
                idl::reply_wait(call, r.as_ref().map_err(|e| *e))
            }
            Ok((idl::Request::Read { run, offset }, call)) => { decoded = "READ";
                let n = service.read(request.badge as u64, pool, run, offset as usize, &mut out).map_err(error);
                idl::reply_read(call, n.map(|n| &out[..n]))
            }
            Ok((idl::Request::Status, call)) => { decoded = "STATUS";
                let (id, loaded) = service.status();
                // The status is the served client's too (KRN: one badge).
                if service.serves(request.badge as u64).is_err() { idl::reply_status(call, &idl::Status::default()) } else {
                    idl::reply_status(call, &idl::Status { model: id[0], revision: id[1], customer: id[2], loaded, runs: service.runs, resets: service.resets, faults: service.faults,
                        quarantined: service.quarantined(), deadline_ms: first::JOB_TIMEOUT_MS as u32 })
                }
            }
            Err(_) => Ok(()),
        };
        if served <= 8 { mind::println!("[A733_NPU] REQUEST {} FROM PID {} BADGE {} CALL {} CAPABILITY {}: {} REPLY {:?}", served, sender, badge, is_call, carried, decoded, replied); }
    }
}

// Nothing to serve: the line acknowledged if it fires, the core left reset and idle.
fn idle(irq: Option<Irq>) -> ! {
    loop {
        if let Ok(r) = Endpoint::SERVICE.recv(RECEIVED_CAP) { if r.irq.is_some() { if let Some(i) = &irq { let _ = i.ack(); } } }
    }
}
