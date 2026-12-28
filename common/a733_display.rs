// The A733's display engine as the firmware hands it over (205-DRV-0142): the desktop layer (VCH0 layer 0) and the
// blender, read at boot and put back on only when they scan the boot screen MIND draws into. Register facts from the
// pinned firmware's SunxiHdmiDxe (edk2-a733 408c9cb0, BSD-2-Clause-Patent): DE at 0x05000000, VCH0 at +0x101000,
// the blender at +0x281000. No `mind` here: init and tests/a733_display_host.rs include it.

pub const DE_COMPATIBLE: &str = "allwinner,display-engine-v352";
pub const DE_BASE: u64 = 0x0500_0000;
pub const DE_SIZE: u64 = 0x40_0000;
/// The HDMI node (the DesignWare controller, its top PHY 0xE0000 above it) and TCON TV 0, as the board's tree has them, for
/// sunxi_display's re-timing (205-DRV-0142).
pub const HDMI_COMPATIBLE: &str = "allwinner,sunxi-hdmi";
pub const HDMI_BASE: u64 = 0x0552_0000;
pub const HDMI_SIZE: u64 = 0x10_0000;
pub const TCON_TV_COMPATIBLE: &str = "allwinner,tcon-tv";
pub const TCON_TV_BASE: u64 = 0x0573_0000;
pub const TCON_TV_SIZE: u64 = 0x1000;
/// VCH0 layer 0's attributes (bit 0: on), its size, its pitch and its address; the blender's pipe enables; DE top's status.
pub const VCH0_ATTR: usize = 0x10_1000;
pub const VCH0_SIZE: usize = 0x10_1004;
pub const VCH0_PITCH: usize = 0x10_100C;
pub const VCH0_ADDR: usize = 0x10_1018;
pub const BLD_CTL: usize = 0x28_1000;
pub const TOP_STATUS: usize = 0x8104;
const LAYER_ON: u32 = 1;
/// The firmware's blender setting: pipe 0 on, fed by channel 0.
pub const BLD_ON: u32 = 0x0000_0101;

/// What was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State { pub attr: u32, pub size: u32, pub pitch: u32, pub addr: u32, pub bld: u32, pub top: u32 }

/// What init does with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The layer and the blender scan the boot screen already.
    Showing,
    /// The layer scans the boot screen but it or the blender is off: these masked writes put them back.
    Restore([(usize, u32, u32); 2]),
    /// The layer reads another address (or none): nothing is written.
    OtherBuffer,
}

/// The decision for a boot screen at `screen` (its physical address; the DE takes 32 bits).
pub fn decide(s: State, screen: u64) -> Decision {
    if screen == 0 || screen >> 32 != 0 || s.addr != screen as u32 { return Decision::OtherBuffer; }
    if s.attr & LAYER_ON != 0 && s.bld & BLD_ON == BLD_ON { return Decision::Showing; }
    Decision::Restore([(VCH0_ATTR, LAYER_ON, LAYER_ON), (BLD_CTL, BLD_ON, BLD_ON)])
}
