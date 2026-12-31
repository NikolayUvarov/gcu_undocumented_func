//! Which platform nodes' registers `init` writes when it starts a service again (100004-KRN-0464). It gives up the platform
//! privilege at READY and keeps, for these alone, a capability to write them (`PLATFORM_NODE`, MC-3.1, MC-3.12).

/// A node a restart writes, by its part on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit { Ccu, Syscon, Pins, CodecAnalog }

/// The nodes the restart of `service` writes: `emac_open`, `codec_open` and `display_open`, called again.
pub fn units(service: &str) -> &'static [Unit] {
    match service {
        "sun8i_emac" => &[Unit::Ccu, Unit::Pins, Unit::Syscon],
        "audio_gw" => &[Unit::Ccu, Unit::CodecAnalog],
        "sunxi_display" => &[Unit::Ccu, Unit::Syscon],
        _ => &[],
    }
}
