// Orange Pi 4 Pro only (205-KRN-0375). Never infer ECAM from a DesignWare aperture.
use super::{a733_pcie as host, devicetree, fdt, platform};
use host::Read;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, Ordering};

static BOARD: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
pub fn select() { BOARD.store(true, Ordering::Release); }
pub fn owns(start: u64, end: u64) -> bool { BOARD.load(Ordering::Acquire) && host::owns(start, end) }

#[derive(Default)]
struct Access { at: u32, value: u32, fault: (u64, u64) }
impl Access {
    fn load(&mut self, at: u32) -> Option<u32> {
        self.at = at;
        self.value = platform::read_contained(at as usize).map_err(|e| self.fault = e).ok()?;
        Some(self.value)
    }
    fn refused(&self) {
        READY.store(false, Ordering::Release);
        let _ = writeln!(crate::PanicSerial, "MIND CORE KERNEL: A733 PCIE REFUSED AT {:#X} VALUE {:#X} FAULT {} ESR {:#X}\r", self.at, self.value, self.fault.0, self.fault.1);
    }
}
impl Read for Access {
    fn ccu(&mut self, offset: u32) -> Option<u32> { self.load(host::CCU + offset) }
    fn dbi(&mut self, offset: u32) -> Option<u32> { self.load(host::DBI + offset) }
    fn cfg0(&mut self, offset: u32) -> Option<u32> { self.load(host::CFG + offset) }
}
impl host::Endpoint for Access {
    fn command(&mut self, word: u16) -> Option<()> {
        self.at = host::CFG + 4;
        self.value = word as u32;
        platform::retained_command(word).map_err(|e| self.fault = e).ok()
    }
    fn nvme(&mut self, offset: u32) -> Option<u32> { self.load(host::BAR + offset) }
    fn observed(&mut self, state: &host::Status) {
        let _ = writeln!(crate::PanicSerial, "MIND CORE KERNEL: A733 PCIE VS {:#X} CAP.LO {:#X} CC {:#X} CSTS {:#X}\r", state.version, state.cap_low, state.cc, state.csts);
    }
}

// Called once after cpu::prepare and before the boot-services pages enter the frame pool.
pub unsafe fn probe(address: u64, map: &[crate::abi::StatPhys]) -> bool {
    if !BOARD.load(Ordering::Acquire) { return true; }
    let binding = devicetree::blob(address).and_then(fdt::Tree::open).and_then(|tree| host::bind(&tree));
    let conflict = map.iter().any(|r| r.pages.checked_mul(4096).is_none_or(|n| host::conflict(r.start, n, matches!(r.kind, 1..=10 | 14))));
    if binding.is_none() || conflict || platform::dma_coherent() || super::pcicfg::ecam().is_some() {
        crate::serial_print("MIND CORE KERNEL: A733 PCIE REFUSED: TREE, FIRMWARE MAP OR DMA POLICY\n");
        return false;
    }
    let mut io = Access::default();
    let Some(disk) = binding.and_then(|h| h.retained(&mut io)) else { io.refused(); return false };
    let _ = writeln!(crate::PanicSerial, "MIND CORE KERNEL: A733 PCIE 1F6D:ABCD LINK UP 01:00.0 ID {:08X} CLASS {:06X} BAR {:#X} CMD {:#X}\r", disk.id, host::CLASS, disk.bar, disk.command);
    if disk.park(&mut io).is_none() { io.refused(); return false; }
    READY.store(true, Ordering::Release);
    true
}
pub fn endpoint() -> Option<(u32, u32, u64)> {
    READY.load(Ordering::Acquire).then_some((host::ID, host::CLASS, host::BAR as u64))
}

pub fn read(bus: u8, dev: u8, function: u8, offset: u8) -> u32 {
    let Some(at) = host::cfg_offset(bus, dev, function, offset).filter(|_| endpoint().is_some()) else { return u32::MAX };
    let mut io = Access::default();
    host::link(&mut io).and_then(|_| io.cfg0(at)).unwrap_or_else(|| { io.refused(); u32::MAX })
}
pub fn write(bus: u8, dev: u8, function: u8, offset: u8, value: u32) {
    if endpoint().is_none() || host::cfg_offset(bus, dev, function, offset) != Some(4) || offset != 4 { return; }
    let mut io = Access::default();
    if host::transition(&mut io, value).is_none() { io.refused(); }
}
