// The Allwinner SoCs' watchdog (100004-PRT-0015): the A31's, which the A64, the H5 and the H616 name in their device
// trees, at the base board.rs's WATCHDOG holds; its registers as the SoCs' user manuals name them. Armed with the tick to
// reset the whole system 16 s after the last feed (its longest interval), fed every second from the boot CPU's tick, and
// stopped before a halt the kernel chose and a power-off. Before a reboot it is armed at its shortest interval instead:
// TF-A's SYSTEM_RESET on the H5 writes another watchdog (R_WDOG) and does not come back (100004-PRT-0020). QEMU's `virt`
// has none. The register code is sunxi_wdt.rs.
// With it, the board's status LED the device tree names (100004-PRT-0019): its pin made an output, then flipped on the
// same tick, so an LED that stays lit or dark means the tick stopped, as the watchdog sees it. The kernel keeps that
// port's registers (platform.rs): no service drives an Allwinner pin controller yet.
use super::sunxi_wdt::{arm, arm_at, disable, restart, Layout, Registers, A31, V103, HALF, SECONDS};
use core::fmt::Write;
use core::sync::atomic::{AtomicUsize, Ordering};

// Its base while it runs; 0: none, or stopped.
static BASE: AtomicUsize = AtomicUsize::new(0);
// The status LED's port while it blinks; 0: none.
static LED: AtomicUsize = AtomicUsize::new(0);

struct Mapped(usize);

impl Registers for Mapped {
    fn read(&mut self, offset: usize) -> u32 { unsafe { core::ptr::read_volatile((self.0 + offset) as *const u32) } }
    fn write(&mut self, offset: usize, value: u32) { unsafe { core::ptr::write_volatile((self.0 + offset) as *mut u32, value) } }
}

struct Watchdog(usize);
impl Registers for Watchdog {
    fn layout(&self) -> Layout { if super::board::get(&super::board::WATCHDOG_V103) != 0 { V103 } else { A31 } }
    fn read(&mut self, offset: usize) -> u32 { Mapped(self.0).read(offset) }
    fn write(&mut self, offset: usize, value: u32) { Mapped(self.0).write(offset, value); }
}

/// Nothing to arm before the page tables here: the A31's timer is MMIO (801-KRN-0258).
pub fn early() {}

/// Arms the watchdog the device tree names and starts its status LED; the boot lines name them, or say there is none.
pub fn start() {
    let (port, pin) = (super::board::get(&super::board::STATUS_LED), super::board::get(&super::board::STATUS_PIN));
    if port == 0 { crate::serial_print("MIND CORE KERNEL: STATUS LED: NONE THIS KERNEL BLINKS\n"); } else {
        let mut pins = Mapped(port);
        let (config, shift) = (pin / 8 * 4, pin % 8 * 4); // four bits a pin, 1: an output
        let value = pins.read(config) & !(7 << shift) | 1 << shift;
        pins.write(config, value);
        LED.store(port, Ordering::Release);
        let _ = writeln!(crate::PanicSerial, "MIND CORE KERNEL: STATUS LED: PIN {} OF THE PORT AT {:#x}, FLIPPED EVERY SECOND BY THE BOOT CPU'S TICK\r", pin, port);
    }
    let base = super::board::get(&super::board::WATCHDOG);
    if base == 0 { return crate::serial_print("MIND CORE KERNEL: WATCHDOG: NONE (THE FIRMWARE NAMES NO WATCHDOG THIS KERNEL DRIVES)\n"); }
    let kind = if super::board::get(&super::board::WATCHDOG_V103) != 0 { "V103" } else { "A31" };
    match arm(&mut Watchdog(base)) {
        Ok(()) => {
            BASE.store(base, Ordering::Release);
            let _ = writeln!(crate::PanicSerial, "MIND CORE KERNEL: WATCHDOG: ALLWINNER {} AT {:#x}, A RESET AFTER {} S WITHOUT THE BOOT CPU'S TICK\r", kind, base, SECONDS);
        }
        Err(why) => { let _ = writeln!(crate::PanicSerial, "MIND CORE KERNEL: WATCHDOG: NONE (ALLWINNER {} AT {:#x}: {})\r", kind, base, why); }
    }
}

/// Whether this watchdog's reset ended the last run: the A31's keeps no status that says so.
pub fn restarted() -> bool { false }
pub fn hardware_end() -> bool { false }

/// On the boot CPU's tick, every second.
pub fn feed() {
    let base = BASE.load(Ordering::Relaxed);
    if base != 0 { restart(&mut Watchdog(base)); }
    let port = LED.load(Ordering::Relaxed);
    if port != 0 { let mut pins = Mapped(port); let value = pins.read(0x10) ^ 1 << super::board::get(&super::board::STATUS_PIN); pins.write(0x10, value); }
}

/// Before a halt the kernel chose, a reboot or a power-off.
pub fn stop() {
    let base = BASE.swap(0, Ordering::AcqRel);
    if base != 0 { disable(&mut Watchdog(base)); }
}

/// Before a reboot (100004-PRT-0020): no longer fed, and armed to reset the system 0.5 s on, before TF-A's own 1 s wait
/// ends in a panic; where the firmware's reset works, it comes first.
pub fn backstop() {
    BASE.store(0, Ordering::Release);
    let base = super::board::get(&super::board::WATCHDOG);
    if base != 0 && arm_at(&mut Watchdog(base), HALF).is_ok() { crate::serial_print("MIND CORE KERNEL: WATCHDOG: A RESET IN 0.5 S UNLESS THE FIRMWARE'S COMES FIRST\n"); }
}
