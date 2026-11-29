// What every controller's bus keeps of a device's interfaces (main.rs for xHCI, ehci.rs), and the classes it serves;
// a module of its own so that tests/usb_ehci_host.rs builds ehci.rs with these very items.
use mind::usb::Interface;

pub const MAX_INTERFACES: usize = 4;
pub const CLASS_HUB: u8 = 9;
pub const SERVED: [u8; 4] = [1, 3, 8, 0x0E]; // audio, HID, mass storage, video: the classes with a class driver

/// An interface and the badge of the class driver that claimed it (0: none).
#[derive(Clone, Copy, Default)]
pub struct Iface { pub info: Interface, pub owner: u16 }

pub fn speed_name(speed: u8) -> &'static str { match speed { 1 => "FULL", 2 => "LOW", 3 => "HIGH", 4 => "SUPER", _ => "?" } }
