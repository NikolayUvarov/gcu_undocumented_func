// PCI devices for ring 3 drivers: enumeration, BARs, decoding, MSI-X. Configuration access, the legacy interrupt
// line and the MSI address are the architecture's (arch/*/pcicfg.rs, issue 202).
use crate::pcicfg::{read, write};

#[derive(Clone, Copy, Default)]
pub struct Bar { pub base: u64, pub size: u64, pub io: bool }

#[derive(Clone, Copy)]
pub struct Device { pub class: u32, pub id: u32, pub bars: [Bar; 6], pub irq: u8, bus: u8, device: u8, function: u8, pub granted: bool, pub windows: [(u64, u64); 2], pub mastered_at_boot: bool }

impl Device {
    /// PCI location as bus << 8 | device << 3 | function (observation only: configuration space stays the kernel's).
    pub fn location(&self) -> u32 { (self.bus as u32) << 8 | (self.device as u32) << 3 | self.function as u32 }
}

// BAR size is determined by writing all ones with decoding disabled; the command register is restored afterwards.
// A bridge (header type 1) has two BARs: what follows them is its bus numbers and windows.
unsafe fn bars(bus: u8, device: u8, function: u8) -> [Bar; 6] {
    let mut result = [Bar::default(); 6];
    let count = match (read(bus, device, function, 0x0C) >> 16) & 0x7F { 0 => 6, 1 => 2, _ => 0 };
    let command = read(bus, device, function, 0x04);
    write(bus, device, function, 0x04, command & !0x3);
    let mut index = 0;
    while index < count {
        let offset = 0x10 + index as u8 * 4;
        let original = read(bus, device, function, offset);
        write(bus, device, function, offset, 0xFFFF_FFFF);
        let mask = read(bus, device, function, offset);
        write(bus, device, function, offset, original);
        if original & 1 != 0 {
            let size = (!(mask & 0xFFFF_FFFC) as u64 + 1) & 0xFFFF;
            result[index] = Bar { base: (original & 0xFFFF_FFFC) as u64, size, io: true };
        } else if mask != 0 {
            let wide = (original >> 1) & 3 == 2;
            let (mut base, mut size_mask) = ((original & 0xFFFF_FFF0) as u64, (mask & 0xFFFF_FFF0) as u64 | 0xFFFF_FFFF_0000_0000);
            if wide && index + 1 < count {
                let high = read(bus, device, function, offset + 4);
                write(bus, device, function, offset + 4, 0xFFFF_FFFF);
                let high_mask = read(bus, device, function, offset + 4);
                write(bus, device, function, offset + 4, high);
                base |= (high as u64) << 32; size_mask = (size_mask & 0xFFFF_FFFF) | (high_mask as u64) << 32;
            }
            result[index] = Bar { base, size: !size_mask + 1, io: false };
            if wide { index += 1; }
        }
        index += 1;
    }
    write(bus, device, function, 0x04, command);
    result
}

// A bridge's memory windows (base, end): non-prefetchable and prefetchable; (0, 0) for one it does not forward.
unsafe fn windows(bus: u8, device: u8, function: u8) -> [(u64, u64); 2] {
    if (read(bus, device, function, 0x0C) >> 16) & 0x7F != 1 { return [(0, 0); 2]; }
    let memory = read(bus, device, function, 0x20);
    let (base, limit) = (((memory & 0xFFF0) as u64) << 16, ((memory >> 16 & 0xFFF0) as u64) << 16 | 0xF_FFFF);
    let prefetch = read(bus, device, function, 0x24);
    let wide = prefetch & 0xF == 1;
    let high = |offset| if wide { (read(bus, device, function, offset) as u64) << 32 } else { 0 };
    let (pbase, plimit) = (((prefetch & 0xFFF0) as u64) << 16 | high(0x28), ((prefetch >> 16 & 0xFFF0) as u64) << 16 | 0xF_FFFF | high(0x2C));
    let window = |b: u64, l: u64| if l > b { (b, l + 1) } else { (0, 0) };
    [window(base, limit), window(pbase, plimit)]
}

// Intel 7, 8 and 9 series chipsets (from 2012, Intel Macs among them) give their USB ports to the EHCI controllers
// until the system hands them to the xHCI one (issue 164): Panther Point, Lynx Point (and LP), Wildcat Point (and LP).
const INTEL_SWITCHABLE_XHCI: [u32; 5] = [0x1E31_8086, 0x8C31_8086, 0x9C31_8086, 0x8CB1_8086, 0x9CB1_8086];

// USB 3 SuperSpeed on every port that has it (USB3_PSSEN from USB3PRM), USB 2 to xHCI (XUSB2PR from XUSB2PRM).
unsafe fn route_to_xhci(bus: u8, device: u8, function: u8) {
    write(bus, device, function, 0xD8, read(bus, device, function, 0xDC));
    write(bus, device, function, 0xD0, read(bus, device, function, 0xD4));
    // The ports the firmware lets move (its masks) and those that moved: a port left on EHCI is not seen (211-PRT-0004).
    let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!(
        "MIND CORE KERNEL: PCI: INTEL XHCI: USB PORTS ROUTED FROM EHCI TO XHCI (USB 2 {:X} OF MASK {:X}, USB 3 {:X} OF MASK {:X})\n",
        read(bus, device, function, 0xD0), read(bus, device, function, 0xD4), read(bus, device, function, 0xD8), read(bus, device, function, 0xDC)));
}

// EHCI (211-DRV-0004): firmware with legacy USB support owns the controller through the USBLEGSUP semaphore, in
// configuration space at HCCPARAMS.EECP; the system takes it before a driver runs, as drivers cannot write there.
unsafe fn ehci_handoff(bus: u8, device: u8, function: u8, bar: Bar) {
    if bar.io || bar.base == 0 || bar.base >= 1 << 32 { return; }
    let command = read(bus, device, function, 0x04);
    write(bus, device, function, 0x04, command | 0x2); // memory decoding, for HCCPARAMS
    let hcc = core::ptr::read_volatile((bar.base + 8) as *const u32);
    write(bus, device, function, 0x04, command);
    let eecp = (hcc >> 8) as u8 & 0xFC;
    if eecp < 0x40 || read(bus, device, function, eecp) & 0xFF != 1 { return; }
    write(bus, device, function, eecp, read(bus, device, function, eecp) | 1 << 24); // OS owned
    let released = (0..50_000_000).any(|_| { core::hint::spin_loop(); read(bus, device, function, eecp) & 1 << 16 == 0 });
    write(bus, device, function, eecp + 4, 0); // no SMIs from the controller
    let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!("MIND CORE KERNEL: PCI: EHCI {:02X}:{:02X}.{}: {}\n", bus, device, function,
        if released { "TAKEN FROM THE FIRMWARE" } else { "THE FIRMWARE DID NOT LET GO" }));
}

// The BCM4331 in Macs (550-KRN-0082): the firmware leaves its 802.11 core running, and cutting its bus mastering under
// it leaves the core's agent with an operation pending that stops the machine at the core's first access. The core is
// reset first, as Linux's early quirk does: through BAR0's second window, which the firmware points at the core's agent.
const BCM4331: u32 = 0x4331_14E4;
const BCM4331_AGENT: u32 = 0x1810_1000;
unsafe fn bcm4331_stop_core(bus: u8, device: u8, function: u8, bar: Bar) {
    let say = |what: core::fmt::Arguments| { let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!("MIND CORE KERNEL: PCI: {:02X}:{:02X}.{} BCM4331: {}\n", bus, device, function, what)); };
    if read(bus, device, function, 0x04) & 0x4 == 0 { return; } // not mastering: the core is not writing to memory
    if bar.io || bar.base == 0 || bar.base + 0x2000 > crate::mmu::IDENTITY_END { say(format_args!("BAR0 NOT REACHABLE, 802.11 CORE NOT STOPPED")); return; }
    if let Some(pm) = capability_at(bus, device, function, 0x01) {
        if read(bus, device, function, pm + 4) & 3 != 0 { say(format_args!("NOT IN D0, 802.11 CORE LEFT AS IS")); return; }
    }
    let window = read(bus, device, function, 0xAC);
    if window != BCM4331_AGENT { say(format_args!("BAR0 WINDOW 2 AT {:08X}, NOT THE 802.11 CORE'S AGENT: NOT STOPPED", window)); return; }
    let command = read(bus, device, function, 0x04);
    write(bus, device, function, 0x04, command | 0x2); // memory decoding, for the agent
    let (control, status) = ((bar.base + 0x1800) as *mut u32, (bar.base + 0x1804) as *const u32);
    let before = status.read_volatile();
    for _ in 0..30 { if status.read_volatile() == 0 { break; } crate::clock::spin_us(10); }
    control.write_volatile(1);
    let _ = control.read_volatile();
    crate::clock::spin_us(1);
    control.write_volatile(0);
    let _ = control.read_volatile();
    crate::clock::spin_us(10);
    let after = status.read_volatile();
    write(bus, device, function, 0x04, command);
    say(format_args!("802.11 CORE RESET BEFORE ITS BUS MASTERING IS TURNED OFF (RESET STATUS {:08X}, NOW {:08X})", before, after));
}

// Bus mastering the firmware left on is turned off until a driver is granted the function (550-KRN-0070): until then it
// cannot reach memory. Bridges carry their devices' DMA and a display controller may scan out the boot screen: left as is.
unsafe fn stop_mastering(bus: u8, device: u8, function: u8, class: u32) -> bool {
    let command = read(bus, device, function, 0x04);
    if command & 0x4 == 0 || matches!(class >> 16, 0x03 | 0x06) { return false; }
    write(bus, device, function, 0x04, command & !0x4);
    let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!("MIND CORE KERNEL: PCI: {:02X}:{:02X}.{} CLASS {:06X}: BUS MASTERING TURNED OFF UNTIL A DRIVER HAS IT\n", bus, device, function, class));
    true
}

// All PCI functions with their class code, BARs and legacy IRQ line; decoding is not enabled here.
pub unsafe fn enumerate() -> alloc::vec::Vec<Device> {
    let mut devices = alloc::vec::Vec::new();
    // A733 CFG0 names only this endpoint. No BAR sizing writes, bus sweep or IRQ routing.
    #[cfg(target_arch = "aarch64")]
    if let Some((id, class, base)) = crate::pcicfg::endpoint() {
        let mut bars = [Bar::default(); 6];
        bars[0] = Bar { base, size: 0x4000, io: false };
        devices.push(Device { class, id, bars, irq: 0, bus: 1, device: 0, function: 0, granted: false, windows: [(0, 0); 2], mastered_at_boot: true });
        return devices;
    }
    let Some(last) = crate::pcicfg::last_bus() else { return devices };
    for bus in 0..=last {
        for device in 0..32u8 {
            if read(bus, device, 0, 0) & 0xFFFF == 0xFFFF { continue; }
            let functions = if read(bus, device, 0, 0x0C) & 0x0080_0000 != 0 { 8 } else { 1 };
            for function in 0..functions {
                if read(bus, device, function, 0) & 0xFFFF == 0xFFFF { continue; }
                let class = read(bus, device, function, 0x08) >> 8;
                let id = read(bus, device, function, 0); // vendor | device << 16
                let irq = crate::pcicfg::line(bus, device, function);
                if class == 0x0C_03_30 && INTEL_SWITCHABLE_XHCI.contains(&id) { route_to_xhci(bus, device, function); }
                let bars = bars(bus, device, function);
                if class == 0x0C_03_20 { ehci_handoff(bus, device, function, bars[0]); }
                if id == BCM4331 { bcm4331_stop_core(bus, device, function, bars[0]); }
                let mastered_at_boot = stop_mastering(bus, device, function, class);
                devices.push(Device { class, id, bars, irq, bus, device, function, granted: false, windows: windows(bus, device, function), mastered_at_boot });
            }
        }
    }
    devices
}

// Moves memory BAR `index` to `base` (below 4 GiB) with decoding off; false if the device did not take it.
pub unsafe fn move_bar(device: &mut Device, index: usize, base: u64) -> bool {
    let (bus, dev, function, offset) = (device.bus, device.device, device.function, 0x10 + index as u8 * 4);
    let command = read(bus, dev, function, 0x04);
    write(bus, dev, function, 0x04, command & !0x2);
    let original = read(bus, dev, function, offset);
    write(bus, dev, function, offset, (base as u32 & 0xFFFF_FFF0) | (original & 0xF));
    if (original >> 1) & 3 == 2 && index < 5 { write(bus, dev, function, offset + 4, (base >> 32) as u32); }
    let taken = read(bus, dev, function, offset) & 0xFFFF_FFF0 == base as u32 & 0xFFFF_FFF0;
    if !taken { write(bus, dev, function, offset, original); }
    write(bus, dev, function, 0x04, command);
    if taken { device.bars[index].base = base; }
    taken
}

#[path = "pci_control.rs"]
mod control;

struct CommandAccess<'a>(&'a Device);
impl control::Access for CommandAccess<'_> {
    fn read(&mut self) -> u32 { unsafe { config(self.0, 4) } }
    fn write_command(&mut self, value: u16) { unsafe { command(self.0, value); } }
}

// Readback must confirm stopping before init clears a driver's retained DMA region. The BCM4331's 802.11 core is reset
// first, as at boot: a stop while it writes what it receives would leave its agent wedged (550-KRN-0157).
pub unsafe fn quiesce(device: &Device) -> bool {
    if device.id == BCM4331 { bcm4331_stop_core(device.bus, device.device, device.function, device.bars[0]); }
    control::transition(&mut CommandAccess(device), control::Mode::Stopped)
}

// New Realtek drivers install their rings before explicitly enabling bus mastering.
pub unsafe fn registers_only(device: &Device) -> bool { control::transition(&mut CommandAccess(device), control::Mode::Registers) }

// A memory BAR's grant: memory decoding and mastering; I/O decoding stays as the firmware or an I/O grant left it.
pub unsafe fn enable_memory(device: &Device) -> bool { control::transition(&mut CommandAccess(device), control::Mode::Memory) }

// Request only address spaces the function implements; unsupported Command bits may be hardwired to zero.
pub unsafe fn enable(device: &Device) -> bool {
    let decode = device.bars.iter().filter(|bar| bar.size != 0).fold(0, |bits, bar| bits | if bar.io { 1 } else { 2 });
    control::transition(&mut CommandAccess(device), control::Mode::Dma { decode })
}

/// A dword of the device's configuration space (offset < 256, aligned down to 4); reading has no side effects.
pub unsafe fn config(device: &Device, offset: u8) -> u32 { read(device.bus, device.device, device.function, offset) }

// Write only Command; zeroes in the adjacent Status halfword preserve its write-one-to-clear flags.
pub unsafe fn command(device: &Device, value: u16) { write(device.bus, device.device, device.function, 4, value as u32); }

// Offset of the function's capability `id` in configuration space.
unsafe fn capability_at(bus: u8, device: u8, function: u8, id: u8) -> Option<u8> {
    if read(bus, device, function, 0x04) >> 16 & 0x10 == 0 { return None; }
    let mut at = read(bus, device, function, 0x34) as u8 & 0xFC;
    for _ in 0..48 {
        if at < 0x40 { return None; }
        let header = read(bus, device, function, at);
        if header as u8 == id { return Some(at); }
        at = (header >> 8) as u8 & 0xFC;
    }
    None
}

unsafe fn capability(device: &Device, id: u8) -> Option<u8> { capability_at(device.bus, device.device, device.function, id) }

/// Address of MSI-X table entry `entry` of the device (in a memory BAR below 4 GiB), or None.
pub unsafe fn msix_entry(device: &Device, entry: u16) -> Option<u64> {
    let cap = capability(device, 0x11)?;
    let control = config(device, cap) >> 16;
    if entry as u32 > control & 0x7FF { return None; }
    let table = config(device, cap + 4);
    let bar = *device.bars.get((table & 7) as usize)?;
    let at = bar.base.checked_add((table & !7) as u64 + 16 * entry as u64)?;
    (!bar.io && bar.size != 0 && at + 16 <= crate::mmu::IDENTITY_END && at + 16 <= bar.base + bar.size).then_some(at)
}

/// Aims the device's MSI (one message, Multiple Message Enable 0) at MSI vector `index`, unmasked, and turns it on; None
/// without the capability (550-KRN-0091: the BCM4331 has MSI, not MSI-X).
pub unsafe fn msi(device: &Device, index: usize) -> Option<()> {
    if config(device, 4) == u32::MAX { return None; }
    let (target, data) = crate::pcicfg::msi_message(device.location(), index)?;
    let cap = capability(device, 0x05)?;
    let header = config(device, cap);
    let control = header >> 16;
    let (wide, masking) = (control & 0x80 != 0, control & 0x100 != 0);
    // Configuration-space programming must not change decode or bus-master state.
    write(device.bus, device.device, device.function, cap + 4, target as u32);
    let data_at = if wide { write(device.bus, device.device, device.function, cap + 8, (target >> 32) as u32); cap + 12 } else { cap + 8 };
    write(device.bus, device.device, device.function, data_at, data & 0xFFFF);
    if masking { write(device.bus, device.device, device.function, data_at + 4, 0); }
    write(device.bus, device.device, device.function, cap, (header & 0xFFFF) | ((control & !0x70) | 1) << 16);
    Some(())
}

/// Masks or unmasks MSI-X entry `entry` (its vector control), or the device's MSI for `entry` u16::MAX: its mask bit
/// with per-vector masking, else its enable bit (000-KRN-0077). False without the capability.
pub unsafe fn msi_mask(device: &Device, entry: u16, masked: bool) -> bool {
    if entry != u16::MAX {
        let Some(at) = msix_entry(device, entry) else { return false };
        let control = (at as *mut u32).add(3);
        control.write_volatile(control.read_volatile() & !1 | masked as u32);
        return true;
    }
    let Some(cap) = capability(device, 0x05) else { return false };
    let header = config(device, cap);
    let control = header >> 16;
    if control & 0x100 != 0 {
        let at = cap + if control & 0x80 != 0 { 16 } else { 12 };
        write(device.bus, device.device, device.function, at, config(device, at) & !1 | masked as u32);
    } else {
        write(device.bus, device.device, device.function, cap, (header & 0xFFFF) | (if masked { control & !1 } else { control | 1 }) << 16);
    }
    true
}

/// The device's MSI as programmed: enabled, address, data (the test kernel's check).
#[cfg(feature = "bar-move-test")]
pub unsafe fn msi_state(device: &Device) -> Option<(bool, u64, u32)> {
    let cap = capability(device, 0x05)?;
    let control = config(device, cap) >> 16;
    let low = config(device, cap + 4) as u64;
    let (address, data) = if control & 0x80 != 0 { (low | (config(device, cap + 8) as u64) << 32, config(device, cap + 12)) } else { (low, config(device, cap + 8)) };
    Some((control & 1 != 0, address, data & 0xFFFF))
}

/// Programs the caller-mapped table only when memory decoding is already enabled; never enables bus mastering.
pub unsafe fn msix(device: &Device, entry: u16, index: usize) -> Option<()> {
    let command = config(device, 4);
    if command == u32::MAX || command & 2 == 0 { return None; }
    let (target, data) = crate::pcicfg::msi_message(device.location(), index)?;
    let cap = capability(device, 0x11)?;
    let header = config(device, cap);
    let control = header >> 16;
    if entry as u32 > control & 0x7FF { return None; }
    let at = msix_entry(device, entry)?;
    let entry = at as *mut u32;
    entry.write_volatile(target as u32); entry.add(1).write_volatile((target >> 32) as u32); entry.add(2).write_volatile(data); entry.add(3).write_volatile(0);
    write(device.bus, device.device, device.function, cap, (header & 0xFFFF) | ((control | 0x8000) & !0x4000) << 16);
    Some(())
}
