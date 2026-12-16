#![no_std]
#![no_main]
// The A733's NPU service (178-DRV-0154): init has powered, reset and clocked the VIP9000NANODI and lends its page, its
// line (SPI 65) and a pool below 4 GiB. With `test` it runs the board check (first.rs): the first job against the CPU, the
// probes and shapes, a forced timeout and the job again; then it holds the core reset and idle. No client interface
// yet: 178's accelerator contract is KRN's.
use mind::abi::{BootInfo, CAP_KIND_DMA, CAP_KIND_IRQ, CAP_KIND_MMIO, SLOT_DEV0, SLOT_IRQ, SLOT_MEM};
use mind::dev::{cap_info, Dma, Irq, Mmio};
use mind::ipc::Endpoint;
mod fe;
mod first;
mod job;

const RECEIVED_CAP: usize = 9;
const LOG_PACE_MS: usize = 25;

struct Npu { regs: Mmio, irq: Option<Irq>, fired: bool }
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
        match self.irq {
            Some(_) => { if let Ok(r) = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, ms) { self.fired |= r.irq.is_some(); } }
            None => { let _ = mind::time::sleep(ms as usize); }
        }
    }
    fn acknowledge(&mut self) { if core::mem::take(&mut self.fired) { if let Some(irq) = &self.irq { let _ = irq.ack(); } } }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let args = mind::process::args_str();
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO || cap_info(SLOT_MEM).0 != CAP_KIND_DMA { mind::println!("[A733_NPU] NO REGISTERS OR POOL GRANTED"); idle(None); }
    let Ok(regs) = Mmio::map(SLOT_DEV0) else { mind::println!("[A733_NPU] REGISTERS NOT MAPPED"); idle(None) };
    let Ok(mut pool) = Dma::map(SLOT_MEM) else { mind::println!("[A733_NPU] POOL NOT MAPPED"); idle(None) };
    let irq = (cap_info(SLOT_IRQ).0 == CAP_KIND_IRQ).then_some(Irq(SLOT_IRQ)).filter(|i| i.bind(Endpoint::SERVICE).is_ok());
    let base = pool.physical(0);
    mind::println!("[A733_NPU] {} PAGE {:#x} BYTES, POOL {:#x} ({} BYTES), {}", args, regs.len(), base, pool.len(), if irq.is_some() { "LINE BOUND" } else { "POLLED: NO LINE" });
    let mut npu = Npu { regs, irq, fired: false };
    if args.split_ascii_whitespace().any(|w| w == "test") {
        let len = pool.len();
        // logd keeps 64 records a second from a sender and says how many it refused only at the next: one each 25 ms.
        let report = first::run(&mut npu, pool.bytes(0, len).as_mut_ptr(), len, base, |a| { mind::println!("[A733_NPU] {}", a); let _ = mind::time::sleep(LOG_PACE_MS); });
        let complete = report.passed && report.hang_reset && report.rerun_identical && report.shapes_passed == report.shapes && report.shapes > 0;
        mind::println!("[A733_NPU] TEST {}: FIRST JOB {}, SHAPES {}/{}, TIMEOUT RESET {}, AFTER THE RESET {}", if complete { "COMPLETE" } else { "INCOMPLETE" },
            if report.passed { "PASS" } else if report.done { "FAIL" } else { "NOT DONE" }, report.shapes_passed, report.shapes, report.hang_reset, report.rerun_identical);
    }
    idle(npu.irq);
}

// Nothing to serve yet: the line acknowledged if it fires, the core left reset and idle.
fn idle(irq: Option<Irq>) -> ! {
    loop {
        if let Ok(r) = Endpoint::SERVICE.recv(RECEIVED_CAP) { if r.irq.is_some() { if let Some(i) = &irq { let _ = i.ack(); } } }
    }
}
