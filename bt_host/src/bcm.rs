//! A Broadcom controller over its UART (100004-BLT-0016: the AP6212A's BCM43430A1 on the H5's UART1): what is known of
//! it from its Read Local Version Information answer, before any patch. The driver's bring-up (driver::Bring::up)
//! resets it, reads its version and address, and asks its name.
//!
//! Not done yet, the issue's plan (each a command of the vendor group, OGF 0x3F):
//! - the patchram: Download_Minidriver (0xFC2E), then each record of `BCM43430A1.hcd` sent as the command it is
//!   (Write_RAM, 0xFC4C), then Launch_RAM (0xFC4E) and a wait of ~250 ms before HCI Reset. The file is proprietary: a
//!   script fetches it into `proprietary/` and the image script copies it to `data/firmware/` (AGENTS.md, section 3);
//! - the rate: Update_UART_Baud_Rate (0xFC18) to 1 500 000 baud, then the UART's own divisor changed, which the kernel's
//!   channel must offer (the KRN request of 100004-BLT-0016).
//!
//! Self-contained: tests include it by its path.

/// Broadcom's company identifier (Assigned Numbers, 7.1).
pub const MANUFACTURER: u16 = 15;
pub const UPDATE_BAUD_RATE: u16 = 0xFC18;
pub const DOWNLOAD_MINIDRIVER: u16 = 0xFC2E;
pub const WRITE_RAM: u16 = 0xFC4C;
pub const LAUNCH_RAM: u16 = 0xFC4E;

/// The UART controllers by their ROM's LMP subversion, as Linux's btbcm names them (its bcm_uart_subver_table).
const CHIPS: [(u16, &str); 8] = [
    (0x2209, "BCM43430A1"), (0x2122, "BCM4343A0"), (0x410C, "BCM43430B0"), (0x4106, "BCM4335A0"),
    (0x6119, "BCM4345C0"), (0x6606, "BCM4345C5"), (0x610C, "BCM4354"), (0x6109, "BCM4335C0"),
];

/// The chip a Broadcom UART controller's LMP subversion names, if known.
pub fn chip(lmp_subver: u16) -> Option<&'static str> { CHIPS.iter().find(|c| c.0 == lmp_subver).map(|c| c.1) }

/// The firmware's version as Broadcom writes it, major.minor.build from the LMP subversion, and its build from the HCI
/// revision's low 12 bits.
pub fn firmware(lmp_subver: u16, hci_rev: u16) -> (u8, u8, u8, u16) {
    ((lmp_subver >> 13) as u8, (lmp_subver >> 8 & 0x1F) as u8, lmp_subver as u8, hci_rev & 0x0FFF)
}
