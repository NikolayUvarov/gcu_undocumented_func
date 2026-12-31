// What every controller's bus keeps of a device's interfaces (main.rs for xHCI, ehci.rs, ohci.rs); a module of its own so that the host tests build ehci.rs and ohci.rs with these very items.
use mind::usb::Interface;

pub const MAX_INTERFACES: usize = 4;
pub const CLASS_HUB: u8 = 9;

/// An interface and the badge of the class driver that claimed it (0: none).
#[derive(Clone, Copy, Default)]
pub struct Iface { pub info: Interface, pub owner: u16 }

impl Iface {
    /// Claimed for `badge`: the description its owner gets, which says once that the last one ended without a release.
    pub fn claim(&mut self, badge: u16) -> Interface {
        let info = self.info;
        (self.owner, self.info.left) = (badge, false);
        info
    }
    /// Its owner's instance ended: free, and its device perhaps in the middle of an exchange (000-DRV-0181).
    pub fn leave(&mut self) { (self.owner, self.info.left) = (0, true); }
}

/// A hub's ports whose device was not set up at the first try, and how often in a row the hub itself did not answer
/// (000-DRV-0181). A device whose port was reset for its next owner is lost to it if one try is all it gets.
#[derive(Clone, Copy, Default)]
pub struct PortTries { once: u16, silent: u8 }

impl PortTries {
    /// The device of the port with this bit was not set up: true the first time, when the next scan tries it again.
    pub fn failed(&mut self, bit: u16) -> bool { self.once ^= bit; self.once & bit != 0 }
    /// It was set up, or another one came: the next failure is a first one.
    pub fn settled(&mut self, bit: u16) { self.once &= !bit; }
    /// Whether the port's next try is its first, which waits a second for an answer and not five (000-DRV-0185).
    pub fn first(&self, bit: u16) -> bool { self.once & bit == 0 }
    /// The hub did not say its port's status: true three times in a row, when the next scan asks again.
    pub fn unanswered(&mut self) -> bool { self.silent = self.silent.saturating_add(1); self.silent <= 3 }
    pub fn answered(&mut self) { self.silent = 0; }
}

/// The code of a transfer that ended because nothing is connected to its device's root port any more (211-DRV-0021); 0 is
/// no answer in time, any other the controller's, as xHCI names it.
pub const GONE: u32 = 256;

pub fn speed_name(speed: u8) -> &'static str { match speed { 1 => "FULL", 2 => "LOW", 3 => "HIGH", 4 => "SUPER", _ => "?" } }

/// Descriptors written before the register write that hands them to a controller, and a controller's writes seen
/// before what is read after: on aarch64 a full barrier, as the boards' DMA is uncached and not coherent (100004-KRN-0304).
#[inline(always)]
pub fn barrier() {
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) }
    #[cfg(not(target_arch = "aarch64"))]
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
}
