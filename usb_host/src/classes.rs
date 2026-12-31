// What every controller's bus keeps of a device's interfaces (main.rs for xHCI, ehci.rs, ohci.rs), and the classes it
// serves; a module of its own so that the host tests build ehci.rs and ohci.rs with these very items.
use mind::usb::Interface;

pub const MAX_INTERFACES: usize = 4;
pub const CLASS_HUB: u8 = 9;
pub const SERVED: [u8; 4] = [1, 3, 8, 0x0E]; // audio, HID, mass storage, video: the classes with a class driver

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
